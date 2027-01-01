//! The exports of the app, in the background ([`ExportJobs`]): those of the
//! editor, the share copies and the files of an evening ([`crate::recap`]),
//! in one queue ([`enqueue`], [`enqueue_recap`]).
//!
//! One export runs at a time, the others wait: the job of the highest
//! [`Priority`] is taken first, in the order asked within a priority, and
//! the export that runs is never interrupted for another. One export of the
//! editor at most is in the queue (a second one is refused); the share
//! copies never hold it back, it passes before those that wait.
//!
//! An export belongs to the app, not to the editing session: closing the
//! editor or loading another clip does not stop it. The queue is emptied by
//! the thread `clipper-app-export`, started with the first job and ended
//! with the last one: at `THREAD_PRIORITY_LOWEST` while a copy is written
//! (the decoder of `clipper-edit` has its own lowest-priority thread), back
//! to normal once it is (it then takes the lock of the library to index it,
//! as the engine does for every clip).
//!
//! An export of the editor tells where it is with [`EDITOR_EXPORT`] events.
//! Its copy is indexed at once (`library-changed`) and told in a toast; a
//! failure is told in a toast and leaves no file (`clipper-edit` writes a
//! `.part` and deletes it); a cancellation is not told. A share copy tells
//! nothing to the window and shows no toast: its end goes to
//! [`ExportJob::on_end`] only, and it is indexed only when asked
//! ([`ExportJob::index`]).
//!
//! An AMF encoding beside the one of the replay buffer: when two AMF
//! sessions cannot run together ([`AMF_SHARED`] `false`), a precise export
//! (or a preview proxy) waits while the buffer runs, reading its state every
//! [`POLL`] only while it waits. A fast export never encodes a picture and
//! never waits.
//!
//! Locks: the queue of [`ExportJobs`] is held for a few statements (and
//! while the `waiting` event of an export of the editor asked behind a copy
//! is sent, so that it comes before its `running`), never with another lock
//! of the app, and never while an [`ExportJob::on_end`] is called.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use clipper_edit::{EditError, ExportPlan, Quality, SourceInfo};
use clipper_library::{
    LibraryError, MediaItem, RecycleReport, bring_back, move_to_recycle_bin, rename_no_replace,
};
use serde::Serialize;
use tauri::{AppHandle, Manager};
use windows::Win32::System::Threading::{THREAD_PRIORITY_LOWEST, THREAD_PRIORITY_NORMAL};

use crate::commands::library::media_gone;
use crate::commands::{Events, send};
use crate::host::{EngineHost, notify};
use crate::i18n::tr;
use crate::state::{AppState, LIBRARY_CHANGED, LibraryChange, lock};
use crate::status::Toast;

/// Whether an AMF session of the editor runs beside the one of the replay
/// buffer. Measured by the Task 1 of Plan 5 on the RX 7900 XT of the
/// project: an export at 280 fps beside a 3440×1440 HEVC buffer, no frame
/// of the buffer dropped. `false` would make the precise exports and the
/// preview proxy wait for the buffer to stop.
pub const AMF_SHARED: bool = true;

/// Name of the event that tells where the export is ([`ExportEvent`]).
pub const EDITOR_EXPORT: &str = "editor-export";

/// How often the state of the buffer is read while an encoding waits.
pub const POLL: Duration = Duration::from_secs(1);

/// Least progress between two [`ExportPhase::Running`] events.
const PROGRESS_STEP: f32 = 0.01;

/// Why a second export of the editor is refused while one runs or waits.
pub(crate) fn busy() -> String {
    tr("export.busy", &[])
}

/// Why a job is refused once the queue is stopped ([`ExportJobs::stop`]).
pub(crate) fn closed() -> String {
    tr("export.closing", &[])
}

/// What the user is told of the export of `name` that failed for `detail`.
fn failed(name: &str, detail: &dyn std::fmt::Display) -> String {
    tr("export.failed", &[("name", &name), ("detail", detail)])
}

/// Where an export is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportPhase {
    /// It waits for the buffer to stop (two AMF sessions do not run
    /// together on this machine).
    Waiting,
    Running,
    /// The copy is written (`path`), and indexed (`copy_id`) when it could
    /// be.
    Done,
    /// Nothing was written; `error` says why (in the language in use, an
    /// English detail after the colon).
    Failed,
    /// Nothing was written; nothing to tell.
    Cancelled,
}

/// Payload of [`EDITOR_EXPORT`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ExportEvent {
    /// The clip exported (the original).
    pub media_id: i64,
    pub phase: ExportPhase,
    /// From 0 to 1, never going back while it runs; 1 when done.
    pub progress: f32,
    /// The copy, once done.
    pub path: Option<PathBuf>,
    /// The copy in the index, once done (`None`: not indexed, the next
    /// rescan catches it up).
    pub copy_id: Option<i64>,
    /// What went wrong, when it failed; once done, why the original that
    /// was to be replaced was not (the copy is there beside it).
    pub error: Option<String>,
    /// Once done: the copy took the place of the original (`copy_id` is then
    /// the original's media, its edit settings cleared).
    pub replaced: bool,
}

/// Writes a copy: [`clipper_edit::export`], or a fake in the tests. Any
/// function of its signature is one.
pub(crate) trait Exporter: Send + Sync {
    fn export(
        &self,
        source: &Path,
        info: &SourceInfo,
        plan: &ExportPlan,
        out_dir: &Path,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(f32),
    ) -> Result<PathBuf, EditError>;
}

impl<F> Exporter for F
where
    F: Fn(
            &Path,
            &SourceInfo,
            &ExportPlan,
            &Path,
            &AtomicBool,
            &mut dyn FnMut(f32),
        ) -> Result<PathBuf, EditError>
        + Send
        + Sync,
{
    fn export(
        &self,
        source: &Path,
        info: &SourceInfo,
        plan: &ExportPlan,
        out_dir: &Path,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(f32),
    ) -> Result<PathBuf, EditError> {
        self(source, info, plan, out_dir, cancel, progress)
    }
}

/// Whether the replay buffer records: the engine, or a fake in the tests.
pub(crate) trait BufferWatch: Send + Sync {
    fn buffer_running(&self) -> bool;
}

impl BufferWatch for EngineHost {
    fn buffer_running(&self) -> bool {
        self.status().buffer.is_some()
    }
}

/// What an export works with once its command has answered: the app, or a
/// fake in the tests.
pub(crate) trait ExportEnv: Send + Sync + 'static {
    fn app_state(&self) -> &AppState;
    fn events(&self) -> &dyn Events;
    fn toast(&self, toast: Toast);
    fn buffer(&self) -> &dyn BufferWatch;
    /// Sends files to the recycle bin (a fake in the tests).
    fn recycle(&self, paths: &[PathBuf]) -> Result<RecycleReport, LibraryError> {
        move_to_recycle_bin(paths)
    }
}

impl ExportEnv for AppHandle {
    fn app_state(&self) -> &AppState {
        Manager::state::<AppState>(self).inner()
    }

    fn events(&self) -> &dyn Events {
        self
    }

    fn toast(&self, toast: Toast) {
        notify(self, toast);
    }

    fn buffer(&self) -> &dyn BufferWatch {
        &self.app_state().host
    }
}

/// Names a job of the queue; never given twice.
pub type JobId = u64;

/// Which job runs first, from the first to the last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    /// An export of the editor: the user waits for it.
    Editor,
    /// The copy of a share asked by hand.
    ManualShare,
    /// An evening made into a video or a GIF ([`crate::recap`]).
    Recap,
    /// The copy of a share sent on its own.
    AutoShare,
}

/// How a job ended.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum JobEnd {
    /// The copy is written there.
    Done(PathBuf),
    /// Nothing was written; the technical reason, in English.
    Failed(String),
    /// Nothing was written: cancelled while it ran or before it started
    /// (also when the app exits).
    Cancelled,
}

/// Told the end of a job ([`ExportJob::on_end`]).
pub(crate) type OnEnd = Box<dyn FnOnce(JobEnd) + Send>;

/// The file of an evening, made in the queue as the copies are
/// ([`enqueue_recap`]). It tells its own progress; no event nor toast of
/// the queue.
pub(crate) struct RecapWork {
    /// The name of its file, for the log.
    pub name: String,
    /// Whether it opens an AMF session.
    pub encodes: bool,
    #[allow(clippy::type_complexity)]
    pub run: Box<dyn FnOnce(&AtomicBool) -> Result<PathBuf, EditError> + Send>,
    /// As [`ExportJob::on_end`].
    pub on_end: OnEnd,
}

/// Puts `work` in the queue, after the copies the user waits for and before
/// those sent on their own. Refused as [`enqueue`] refuses.
pub(crate) fn enqueue_recap(env: Arc<dyn ExportEnv>, work: RecapWork) -> Result<JobId, String> {
    push(env, Task::Recap(work))
}

/// The exports of the app: the one that runs and those that wait.
pub struct ExportJobs {
    amf_shared: bool,
    poll: Duration,
    queue: Mutex<Queue>,
    /// The thread that empties the queue (the last one started), waited for
    /// when the app exits.
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
}

#[derive(Default)]
struct Queue {
    /// The last [`JobId`] given.
    last_id: JobId,
    /// In the order asked.
    pending: Vec<Pending>,
    running: Option<Running>,
    /// Whether a thread empties the queue; without one, nothing waits.
    worker: bool,
    /// The app exits ([`ExportJobs::stop`]): nothing more is accepted.
    closed: bool,
}

/// A job that waits.
struct Pending {
    id: JobId,
    env: Arc<dyn ExportEnv>,
    task: Task,
}

/// What a job makes.
enum Task {
    Copy(Arc<dyn Exporter>, Box<ExportJob>),
    Recap(RecapWork),
}

impl Task {
    fn priority(&self) -> Priority {
        match self {
            Task::Copy(_, job) => job.priority,
            Task::Recap(_) => Priority::Recap,
        }
    }
}

/// The job that runs.
struct Running {
    id: JobId,
    priority: Priority,
    cancel: Arc<AtomicBool>,
}

impl Queue {
    /// Whether an export of the editor runs or waits.
    fn has_editor(&self) -> bool {
        let running = self.running.as_ref().map(|running| running.priority);
        running == Some(Priority::Editor)
            || self
                .pending
                .iter()
                .any(|pending| pending.task.priority() == Priority::Editor)
    }

    /// Takes the job to run now: of the highest priority, the first asked.
    fn next(&mut self) -> Option<Pending> {
        let first = self
            .pending
            .iter()
            .enumerate()
            .min_by_key(|(_, pending)| (pending.task.priority(), pending.id))
            .map(|(at, _)| at)?;
        Some(self.pending.remove(first))
    }
}

impl Pending {
    /// Taken out of the queue before it ran: told cancelled.
    fn cancelled(self) {
        let job = match self.task {
            Task::Copy(_, job) => *job,
            Task::Recap(work) => {
                tracing::info!("export of {} cancelled", work.name);
                tell_end(work.on_end, JobEnd::Cancelled);
                return;
            }
        };
        if job.priority == Priority::Editor {
            send(
                self.env.events(),
                EDITOR_EXPORT,
                &ExportEvent {
                    media_id: job.media_id,
                    phase: ExportPhase::Cancelled,
                    progress: 0.0,
                    path: None,
                    copy_id: None,
                    error: None,
                    replaced: false,
                },
            );
        }
        tracing::info!("export of {}.mp4 cancelled", job.plan.file_stem);
        if let Some(on_end) = job.on_end {
            tell_end(on_end, JobEnd::Cancelled);
        }
    }
}

/// Calls `on_end`; its panic goes to the log, not to the thread that tells
/// it (the queue goes on).
fn tell_end(on_end: OnEnd, end: JobEnd) {
    if catch_unwind(AssertUnwindSafe(|| on_end(end))).is_err() {
        tracing::error!("the end of an export panicked");
    }
}

impl Default for ExportJobs {
    fn default() -> Self {
        ExportJobs::new(AMF_SHARED, POLL)
    }
}

/// What one export writes, and from what.
pub(crate) struct ExportJob {
    pub media_id: i64,
    /// The original: only read while the copy is written.
    pub source: PathBuf,
    pub info: SourceInfo,
    /// Its `file_stem` is the name the copy is asked to have.
    pub plan: ExportPlan,
    /// The folder of the original (its game).
    pub out_dir: PathBuf,
    /// When the original was created: given to the copy, so that the
    /// library dates it as the original when its name has no date.
    pub created: Option<SystemTime>,
    pub priority: Priority,
    /// Whether the copy is dated as its original and added to the library
    /// (`library-changed`) once written.
    pub index: bool,
    /// Whether the copy, once written, takes the place of the original
    /// ([`replace_original`]).
    pub replace: bool,
    /// Told the end of the job, exactly once if it was accepted by
    /// [`enqueue`]: on the export thread, or on the thread that cancels a
    /// job that waits. No lock of the queue is held: it may ask for another
    /// job.
    pub on_end: Option<OnEnd>,
}

impl ExportJobs {
    pub(crate) fn new(amf_shared: bool, poll: Duration) -> ExportJobs {
        ExportJobs {
            amf_shared,
            poll,
            queue: Mutex::default(),
            thread: Mutex::default(),
        }
    }

    /// Whether an export runs or waits.
    pub fn busy(&self) -> bool {
        let queue = lock(&self.queue);
        queue.running.is_some() || !queue.pending.is_empty()
    }

    /// Asks the export of the editor, if any, to stop (or not to start);
    /// the share copies go on.
    pub fn cancel(&self) {
        self.cancel_where(|_, priority| priority == Priority::Editor);
    }

    /// Cancels the job `id`: taken out of the queue if it waits, asked to
    /// stop if it runs; nothing if it has ended.
    pub fn cancel_job(&self, id: JobId) {
        self.cancel_where(|job, _| job == id);
    }

    /// The app exits: every job is cancelled, those that wait at once.
    pub fn cancel_all(&self) {
        self.cancel_where(|_, _| true);
    }

    /// Cancels the jobs `which` picks. One that waits is told cancelled
    /// here, on the calling thread; the one that runs, by its own thread
    /// once it has stopped.
    fn cancel_where(&self, which: impl Fn(JobId, Priority) -> bool) {
        let removed: Vec<Pending> = {
            let mut queue = lock(&self.queue);
            let running = queue.running.as_ref();
            if let Some(running) = running.filter(|job| which(job.id, job.priority)) {
                running.cancel.store(true, Ordering::SeqCst);
            }
            let (removed, kept) = std::mem::take(&mut queue.pending)
                .into_iter()
                .partition(|pending| which(pending.id, pending.task.priority()));
            queue.pending = kept;
            removed
        };
        for pending in removed {
            pending.cancelled();
        }
    }

    /// Before an AMF encoding: while two AMF sessions cannot run together
    /// and the buffer runs, waits for it to stop, its state read every
    /// [`POLL`]; `waiting` is called once if it has to. `false`: `cancel`
    /// was raised meanwhile.
    pub(crate) fn wait_for_amf(
        &self,
        buffer: &dyn BufferWatch,
        cancel: &AtomicBool,
        waiting: impl FnOnce(),
    ) -> bool {
        if self.amf_shared || !buffer.buffer_running() {
            return !cancel.load(Ordering::SeqCst);
        }
        waiting();
        loop {
            if cancel.load(Ordering::SeqCst) {
                return false;
            }
            std::thread::sleep(self.poll);
            if cancel.load(Ordering::SeqCst) {
                return false;
            }
            if !buffer.buffer_running() {
                return true;
            }
        }
    }

    /// Waits for the queue to be empty: for its thread to end.
    #[cfg(test)]
    pub(crate) fn join(&self) {
        if let Some(thread) = lock(&self.thread).take() {
            thread.join().unwrap();
        }
    }

    /// Whether the queue is closed because the app exits ([`stop`](Self::stop)):
    /// every job asked is refused.
    pub(crate) fn is_closed(&self) -> bool {
        lock(&self.queue).closed
    }

    /// The app exits: the queue is closed (every job asked from now on is
    /// refused, [`closed`]), every job is cancelled
    /// ([`ExportJobs::cancel_all`]; the `.part` of the export that runs is
    /// deleted) and the export that runs is waited for, `timeout` at most.
    /// `false`: it was still running (the process ends anyway).
    pub fn stop(&self, timeout: Duration) -> bool {
        lock(&self.queue).closed = true;
        self.cancel_all();
        let Some(thread) = lock(&self.thread).take() else {
            return true;
        };
        let since = std::time::Instant::now();
        while !thread.is_finished() {
            if since.elapsed() >= timeout {
                tracing::warn!("the export did not stop within {timeout:?}");
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = thread.join();
        true
    }
}

/// The end of the job that runs: its place is freed before its end is told
/// (the window may ask for another export as soon as it is told this one
/// ended). Dropped without [`Finish::end`] (a panic outside the export
/// itself: dating, indexing…), the place is freed all the same and the end
/// is told `failed`: `on_end` is called, and the window of an export of the
/// editor is never left on `running`.
struct Finish<'a> {
    env: &'a dyn ExportEnv,
    id: JobId,
    media_id: i64,
    /// `<stem>.mp4`, for the messages.
    name: String,
    /// An export of the editor: events and toasts.
    editor: bool,
    on_end: Option<OnEnd>,
    ended: bool,
}

impl Finish<'_> {
    fn free(&self) {
        let mut queue = lock(&self.env.app_state().exports.queue);
        if queue.running.as_ref().map(|running| running.id) == Some(self.id) {
            queue.running = None;
        }
    }

    /// Frees the place, then tells `end` to the one that asked.
    fn over(&mut self, end: JobEnd) {
        self.ended = true;
        self.free();
        if let Some(on_end) = self.on_end.take() {
            tell_end(on_end, end);
        }
    }

    /// Frees the place, then tells `end`; for an export of the editor,
    /// sends `last` and shows `toast`.
    fn end(mut self, end: JobEnd, last: &ExportEvent, toast: Option<Toast>) {
        self.over(end);
        if !self.editor {
            return;
        }
        send(self.env.events(), EDITOR_EXPORT, last);
        if let Some(toast) = toast {
            self.env.toast(toast);
        }
    }
}

impl Drop for Finish<'_> {
    fn drop(&mut self) {
        if self.ended {
            return;
        }
        // The lock of the queue is not taken at the lowest priority.
        crate::editor::set_priority(THREAD_PRIORITY_NORMAL);
        self.free();
        let detail = "the export stopped unexpectedly";
        let message = failed(&self.name, &detail);
        tracing::error!("{message}");
        if let Some(on_end) = self.on_end.take() {
            tell_end(on_end, JobEnd::Failed(detail.into()));
        }
        if !self.editor {
            return;
        }
        send(
            self.env.events(),
            EDITOR_EXPORT,
            &ExportEvent {
                media_id: self.media_id,
                phase: ExportPhase::Failed,
                progress: 0.0,
                path: None,
                copy_id: None,
                error: Some(message.clone()),
                replaced: false,
            },
        );
        self.env.toast(Toast::error(message));
    }
}

/// Puts `job` in the queue of the exports and returns at once; it runs on
/// the export thread when its turn comes ([`Priority`]). Refused, its
/// `on_end` never called: a second export of the editor while one runs or
/// waits ([`busy`]), a queue stopped because the app exits ([`closed`]), or
/// no thread to run it.
///
/// An export of the editor tells where it is with [`EDITOR_EXPORT`]:
/// `waiting` at once when a copy runs, which it lets end.
pub(crate) fn enqueue(
    env: Arc<dyn ExportEnv>,
    exporter: Arc<dyn Exporter>,
    job: ExportJob,
) -> Result<JobId, String> {
    push(env, Task::Copy(exporter, Box::new(job)))
}

/// [`enqueue`], for any job.
fn push(env: Arc<dyn ExportEnv>, task: Task) -> Result<JobId, String> {
    let jobs = &env.app_state().exports;
    // The clip of an export of the editor.
    let editor = match &task {
        Task::Copy(_, job) if job.priority == Priority::Editor => Some(job.media_id),
        _ => None,
    };
    let mut queue = lock(&jobs.queue);
    if queue.closed {
        return Err(closed());
    }
    if editor.is_some() && queue.has_editor() {
        return Err(busy());
    }
    if !queue.worker {
        let worker_env = Arc::clone(&env);
        let thread = std::thread::Builder::new()
            .name("clipper-app-export".into())
            // It waits for the queue, held here, before anything else.
            .spawn(move || work(&*worker_env))
            .map_err(|e| crate::commands::titled(&tr("export.not_started", &[]), e))?;
        queue.worker = true;
        *lock(&jobs.thread) = Some(thread);
    }
    if let Some(media_id) = editor
        && queue.running.is_some()
    {
        // Under the lock: its `running` cannot be sent before.
        send(
            env.events(),
            EDITOR_EXPORT,
            &ExportEvent {
                media_id,
                phase: ExportPhase::Waiting,
                progress: 0.0,
                path: None,
                copy_id: None,
                error: None,
                replaced: false,
            },
        );
    }
    queue.last_id += 1;
    let id = queue.last_id;
    queue.pending.push(Pending {
        id,
        env: Arc::clone(&env),
        task,
    });
    Ok(id)
}

/// The export thread: runs the jobs of the queue of `env` one after the
/// other, and ends once none waits.
fn work(env: &dyn ExportEnv) {
    let jobs = &env.app_state().exports;
    loop {
        let (next, cancel) = {
            let mut queue = lock(&jobs.queue);
            let Some(next) = queue.next() else {
                queue.worker = false;
                return;
            };
            let cancel = Arc::new(AtomicBool::new(false));
            queue.running = Some(Running {
                id: next.id,
                priority: next.task.priority(),
                cancel: Arc::clone(&cancel),
            });
            (next, cancel)
        };
        let Pending {
            id,
            env: job_env,
            task,
        } = next;
        // A panic outside the export itself (told by `Finish`) must not end
        // the thread: the jobs that wait would never run.
        let ran = catch_unwind(AssertUnwindSafe(|| {
            crate::editor::set_priority(THREAD_PRIORITY_LOWEST);
            let finish = |media_id, name, editor, on_end| Finish {
                env: &*job_env,
                id,
                media_id,
                name,
                editor,
                on_end,
                ended: false,
            };
            match task {
                Task::Copy(exporter, mut job) => {
                    let name = format!("{}.mp4", job.plan.file_stem);
                    let editor = job.priority == Priority::Editor;
                    let finish = finish(job.media_id, name, editor, job.on_end.take());
                    run(&*job_env, &*exporter, *job, &cancel, finish);
                }
                Task::Recap(work) => {
                    let finish = finish(0, work.name, false, Some(work.on_end));
                    run_recap(&*job_env, work.encodes, work.run, &cancel, finish);
                }
            }
        }));
        if ran.is_err() {
            tracing::error!("the export thread goes on after a panic");
        }
        // The queue is read at the normal priority.
        crate::editor::set_priority(THREAD_PRIORITY_NORMAL);
    }
}

/// How an export ended.
enum Outcome {
    Done(PathBuf),
    /// The technical reason.
    Failed(String),
    Cancelled,
}

/// The technical reason of an export that panicked.
fn panicked(panic: &(dyn std::any::Any + Send)) -> String {
    let detail = panic
        .downcast_ref::<&str>()
        .map(|text| (*text).to_owned())
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_default();
    format!("the export panicked: {detail}")
}

/// Makes the file of an evening, on the export thread.
fn run_recap(
    env: &dyn ExportEnv,
    encodes: bool,
    make: impl FnOnce(&AtomicBool) -> Result<PathBuf, EditError>,
    cancel: &AtomicBool,
    mut finish: Finish,
) {
    let jobs = &env.app_state().exports;
    let ready = if encodes {
        jobs.wait_for_amf(env.buffer(), cancel, || {})
    } else {
        !cancel.load(Ordering::SeqCst)
    };
    let end = if !ready {
        JobEnd::Cancelled
    } else {
        match catch_unwind(AssertUnwindSafe(|| make(cancel))) {
            Ok(Ok(path)) => JobEnd::Done(path),
            Ok(Err(EditError::Cancelled)) => JobEnd::Cancelled,
            Ok(Err(e)) => JobEnd::Failed(e.to_string()),
            Err(panic) => JobEnd::Failed(panicked(&*panic)),
        }
    };
    crate::editor::set_priority(THREAD_PRIORITY_NORMAL);
    tracing::info!("export of {}: {end:?}", finish.name);
    finish.over(end);
}

/// The export `job`, on the export thread; `finish` frees its place and
/// tells its end.
fn run(
    env: &dyn ExportEnv,
    exporter: &dyn Exporter,
    job: ExportJob,
    cancel: &AtomicBool,
    finish: Finish,
) {
    let jobs = &env.app_state().exports;
    let events = env.events();
    let editor = job.priority == Priority::Editor;
    let tell = |phase: ExportPhase, progress: f32| {
        // A share copy tells nothing to the window.
        if !editor {
            return;
        }
        send(
            events,
            EDITOR_EXPORT,
            &ExportEvent {
                media_id: job.media_id,
                phase,
                progress,
                path: None,
                copy_id: None,
                error: None,
                replaced: false,
            },
        );
    };
    let name = format!("{}.mp4", job.plan.file_stem);

    let encodes = job.plan.quality == Quality::Precise;
    let ready = if encodes {
        jobs.wait_for_amf(env.buffer(), cancel, || tell(ExportPhase::Waiting, 0.0))
    } else {
        !cancel.load(Ordering::SeqCst)
    };
    let outcome = if !ready {
        Outcome::Cancelled
    } else {
        tell(ExportPhase::Running, 0.0);
        let mut sent = 0.0f32;
        let exported = catch_unwind(AssertUnwindSafe(|| {
            exporter.export(
                &job.source,
                &job.info,
                &job.plan,
                &job.out_dir,
                cancel,
                &mut |done| {
                    if done >= sent + PROGRESS_STEP && done < 1.0 {
                        sent = done;
                        tell(ExportPhase::Running, done);
                    }
                },
            )
        }));
        match exported {
            Ok(Ok(path)) => Outcome::Done(path),
            Ok(Err(EditError::Cancelled)) => Outcome::Cancelled,
            Ok(Err(e)) => Outcome::Failed(e.to_string()),
            Err(panic) => Outcome::Failed(panicked(&*panic)),
        }
    };
    // Nothing is encoded any more: the indexing takes the lock of the
    // library, which the engine's dispatch thread takes for every clip it
    // saves; held at the lowest priority, a game would starve it.
    crate::editor::set_priority(THREAD_PRIORITY_NORMAL);

    let mut last = ExportEvent {
        media_id: job.media_id,
        phase: ExportPhase::Cancelled,
        progress: 0.0,
        path: None,
        copy_id: None,
        error: None,
        replaced: false,
    };
    let (end, toast) = match outcome {
        Outcome::Done(mut path) => {
            last.phase = ExportPhase::Done;
            last.progress = 1.0;
            if job.replace {
                match replace_original(env, job.media_id, &path, job.created) {
                    Ok(item) => {
                        last.replaced = true;
                        last.copy_id = Some(item.id);
                        path = item.path;
                    }
                    Err(detail) => last.error = Some(not_replaced(&path, &detail)),
                }
            }
            if job.index && !last.replaced {
                last.copy_id = index(env, &path, job.created);
            }
            let told = |key| tr(key, &[("file", &file_name(&path))]);
            let toast = match &last.error {
                Some(message) => Toast::error(message.clone()),
                None if last.replaced => Toast::info(told("toast.export_replaced")),
                None => Toast::info(told("toast.export_done")),
            };
            last.path = Some(path.clone());
            (JobEnd::Done(path), Some(toast))
        }
        Outcome::Failed(detail) => {
            let message = failed(&name, &detail);
            tracing::warn!("{message}");
            last.phase = ExportPhase::Failed;
            last.error = Some(message.clone());
            (JobEnd::Failed(detail), Some(Toast::error(message)))
        }
        Outcome::Cancelled => {
            tracing::info!("export of {name} cancelled");
            (JobEnd::Cancelled, None)
        }
    };
    finish.end(end, &last, toast);
}

/// The copy at `path` dated as the original (`created`), then indexed and
/// told with `library-changed`. Its id, when it could be indexed. Also for
/// a Discord copy, which the share queue indexes once it knows it fits.
pub(crate) fn index(env: &dyn ExportEnv, path: &Path, created: Option<SystemTime>) -> Option<i64> {
    date_as_original(path, created);
    match env
        .app_state()
        .with_library(|library| library.add_file(path))
    {
        Ok(Ok(Some(item))) => {
            let id = item.id;
            send(env.events(), LIBRARY_CHANGED, &LibraryChange::added(item));
            Some(id)
        }
        // Not in the library folder (moved meanwhile): the copy is there all
        // the same.
        Ok(Ok(None)) => None,
        Ok(Err(e)) => {
            tracing::warn!("{} not indexed: {e}", path.display());
            None
        }
        // No index (told at startup).
        Err(_) => None,
    }
}

fn date_as_original(path: &Path, created: Option<SystemTime>) {
    use std::os::windows::fs::FileTimesExt;
    let Some(created) = created else {
        return;
    };
    let dated = std::fs::File::options()
        .write(true)
        .open(path)
        .and_then(|file| file.set_times(std::fs::FileTimes::new().set_created(created)));
    if let Err(e) = dated {
        tracing::warn!("{} not dated as its original: {e}", path.display());
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// What the user is told when the copy at `path` is written but did not take
/// the place of its original, for `detail`.
pub(crate) fn not_replaced(path: &Path, detail: &str) -> String {
    let message = tr(
        "export.not_replaced",
        &[("file", &file_name(path)), ("detail", &detail)],
    );
    tracing::warn!("{message}");
    message
}

/// « Replace the original »: the original of the media `id` goes to the
/// recycle bin (never deleted for good) and the copy written at `copy`, of
/// the same extension, takes its name. The media stays the same in the
/// library (favourite, shares), its edit settings cleared: they are in the
/// file now. Told with `library-changed`, and answered as indexed.
///
/// `Err`, in words: the original is still there (or back from the recycle
/// bin) and the copy is where it was, not indexed. Refused while the media is
/// being shared (that copy is made from the original) or the library moves.
///
/// The editing session of the media closes: it is made on the original, and
/// its proxy may hold the file open. The page loads it again. The caller
/// does not hold [`crate::editor::proxy_work`].
pub(crate) fn replace_original(
    env: &dyn ExportEnv,
    id: i64,
    copy: &Path,
    created: Option<SystemTime>,
) -> Result<MediaItem, String> {
    let state = env.app_state();
    if state.is_moving() {
        return Err(tr("error.library.undelete_moving", &[]));
    }
    // Where it is now: it may have been renamed during the export.
    let (original, sharing) = state.with_library(|library| {
        let original = library.get(id).map_err(|e| match e {
            LibraryError::NotFound(_) => media_gone(),
            other => other.to_string(),
        })?;
        let shares = library.shares_of(id).map_err(|e| e.to_string())?;
        Ok::<_, String>((
            original.path,
            shares.iter().any(|share| share.stage.is_open()),
        ))
    })??;
    if sharing {
        return Err(tr("export.replace.sharing", &[]));
    }
    date_as_original(copy, created);
    crate::editor::close_session_of(state, id);

    let report = env
        .recycle(std::slice::from_ref(&original))
        .map_err(|e| e.to_string())?;
    if let Some((_, reason)) = report.kept.into_iter().next() {
        return Err(reason);
    }
    let item = state.with_library(|library| {
        rename_no_replace(copy, &original).map_err(|e| e.to_string())?;
        // Its folder may be in an older library folder: as a media restored.
        let item = match library.restore_file(&original) {
            Ok(Some(item)) => item,
            other => {
                // The file is in place: the next rescan reads it.
                tracing::warn!("{} replaced, not indexed: {other:?}", original.display());
                library.get(id).map_err(|e| e.to_string())?
            }
        };
        if let Err(e) = library.set_edit(item.id, None) {
            tracing::warn!("edit settings of media {} not cleared: {e}", item.id);
        }
        Ok::<_, String>(item)
    });
    let item = match item.and_then(|done| done) {
        Ok(item) => item,
        Err(e) => {
            if !original.exists() {
                let back = match report.places.first() {
                    Some((_, place)) => bring_back(place, &original).map_err(|e| e.to_string()),
                    None => Err("its place in the recycle bin is unknown".into()),
                };
                if let Err(why) = back {
                    tracing::error!("{} left in the recycle bin: {why}", original.display());
                }
            }
            return Err(e);
        }
    };
    state.thumbs.forget(item.id);
    tracing::info!("{} replaced by its export", item.path.display());
    send(
        env.events(),
        LIBRARY_CHANGED,
        &LibraryChange {
            updated: vec![item.clone()],
            ..LibraryChange::default()
        },
    );
    Ok(item)
}

/// « Mettre le buffer en pause » of the editor: the buffer is stopped if it
/// runs (`pause`: `EngineAction::PauseBuffer`), never started. One that was
/// left on by its hotkey still is, for the next game or start of the app.
pub(crate) fn pause_buffer(
    buffer: &dyn BufferWatch,
    pause: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    if buffer.buffer_running() {
        pause()
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Instant;

    use clipper_edit::{EditState, Format};
    use serde_json::Value;

    use super::*;
    use crate::commands::editor::tests::{FakeBuffer, master};
    use crate::commands::editor::{
        editor_export_impl, editor_load_impl, editor_open_impl, editor_plan_impl, invalid_name,
    };
    use crate::commands::testing::{Recorder, bin_of, fake_recycle, indexed, state_with_library};

    /// The app as an export sees it, with a buffer and toasts of the test.
    struct TestEnv {
        state: AppState,
        events: Recorder<'static>,
        toasts: Mutex<Vec<Toast>>,
        /// The priority of the thread that showed the last toast.
        toast_priority: Mutex<Option<i32>>,
        buffer: FakeBuffer,
        /// The recycle bin refuses the files.
        bin_refuses: AtomicBool,
    }

    /// The priority of the calling thread.
    fn priority_now() -> i32 {
        use windows::Win32::System::Threading::{GetCurrentThread, GetThreadPriority};
        // SAFETY: the pseudo-handle of the calling thread is always valid.
        unsafe { GetThreadPriority(GetCurrentThread()) }
    }

    impl ExportEnv for TestEnv {
        fn app_state(&self) -> &AppState {
            &self.state
        }

        fn events(&self) -> &dyn Events {
            &self.events
        }

        fn toast(&self, toast: Toast) {
            *lock(&self.toast_priority) = Some(priority_now());
            lock(&self.toasts).push(toast);
        }

        fn buffer(&self) -> &dyn BufferWatch {
            &self.buffer
        }

        fn recycle(&self, paths: &[PathBuf]) -> Result<RecycleReport, LibraryError> {
            if self.bin_refuses.load(Ordering::SeqCst) {
                return Ok(RecycleReport {
                    kept: paths.iter().map(|p| (p.clone(), "in use".into())).collect(),
                    ..RecycleReport::default()
                });
            }
            fake_recycle(&self.state, paths)
        }
    }

    impl TestEnv {
        fn exports(&self) -> Vec<Value> {
            self.events.payloads(EDITOR_EXPORT)
        }

        fn phases(&self) -> Vec<String> {
            self.exports()
                .iter()
                .map(|event| event["phase"].as_str().unwrap().to_owned())
                .collect()
        }

        fn toasts(&self) -> Vec<Toast> {
            lock(&self.toasts).clone()
        }

        /// Waits (10 s at most) for `phase` to be told.
        fn wait_for(&self, phase: &str) {
            let since = Instant::now();
            while !self.phases().iter().any(|told| told == phase) {
                assert!(
                    since.elapsed() < Duration::from_secs(10),
                    "no {phase}: {:?}",
                    self.phases()
                );
                std::thread::sleep(Duration::from_millis(2));
            }
        }

        fn set_buffer(&self, running: bool) {
            self.buffer.0.store(running, Ordering::SeqCst);
        }
    }

    /// When the clip of the tests was created: its name has no date, so
    /// the library dates it so.
    fn long_ago() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_578_000_000)
    }

    /// The clip `Jeu\a.mp4` (a copy of [`master`]) in a library, loaded in
    /// the editor; the exports of the app see AMF as `amf_shared` and read
    /// the buffer every 5 ms.
    fn setup(temp: &Path, amf_shared: bool) -> (Arc<TestEnv>, MediaItem, EditState) {
        clipper_core::init().unwrap();
        let root = temp.join("lib");
        std::fs::create_dir_all(root.join("Jeu")).unwrap();
        let source = root.join("Jeu").join("a.mp4");
        std::fs::copy(master(), &source).unwrap();
        {
            use std::os::windows::fs::FileTimesExt;
            let file = std::fs::File::options().write(true).open(&source).unwrap();
            file.set_times(std::fs::FileTimes::new().set_created(long_ago()))
                .unwrap();
        }
        let mut state = state_with_library(temp, &root);
        state.exports = ExportJobs::new(amf_shared, Duration::from_millis(5));
        let clip = indexed(&state).remove(0);
        editor_open_impl(&state, clip.id).unwrap();
        let view = editor_load_impl(&state, clip.id).unwrap();
        let env = Arc::new(TestEnv {
            state,
            events: Recorder::default(),
            toasts: Mutex::default(),
            toast_priority: Mutex::default(),
            buffer: FakeBuffer(AtomicBool::new(false)),
            bin_refuses: AtomicBool::new(false),
        });
        (env, clip, view.state)
    }

    fn export_with(
        env: &Arc<TestEnv>,
        exporter: impl Exporter + 'static,
        id: i64,
        edit: &EditState,
        name: &str,
    ) -> Result<String, String> {
        let preset = if edit.format.kind().is_vertical() {
            "Vertical · fond flou"
        } else {
            "Original"
        };
        let env: Arc<dyn ExportEnv> = Arc::clone(env) as Arc<dyn ExportEnv>;
        editor_export_impl(env, Arc::new(exporter), id, edit, preset, name, false)
            .map_err(|e| e.message)
    }

    /// The export of `clip` that replaces it, asked and ended.
    fn replace_with(
        env: &Arc<TestEnv>,
        exporter: impl Exporter + 'static,
        edit: &EditState,
        id: i64,
    ) {
        let app: Arc<dyn ExportEnv> = Arc::clone(env) as Arc<dyn ExportEnv>;
        let stem =
            editor_export_impl(app, Arc::new(exporter), id, edit, "Original", "", true).unwrap();
        assert_eq!(stem, "a", "the name it is to have");
        env.state.exports.join();
    }

    /// [`quick`], with another content than the original.
    fn longer(
        source: &Path,
        info: &SourceInfo,
        plan: &ExportPlan,
        out_dir: &Path,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(f32),
    ) -> Result<PathBuf, EditError> {
        use std::io::Write;
        let path = quick(source, info, plan, out_dir, cancel, progress)?;
        // An empty `free` box: still an MP4.
        std::fs::File::options()
            .append(true)
            .open(&path)?
            .write_all(b"\0\0\0\x08free")?;
        Ok(path)
    }

    #[test]
    fn an_export_replaces_its_original_when_asked() {
        let temp = tempfile::tempdir().unwrap();
        let (env, clip, edit) = setup(temp.path(), AMF_SHARED);
        env.state
            .with_library(|library| {
                library.set_favourite(&[clip.id], true).unwrap();
                library.set_edit(clip.id, Some("{}")).unwrap();
            })
            .unwrap();
        replace_with(&env, longer, &edit, clip.id);

        assert_eq!(files_of(clip.path.parent().unwrap()), ["a.mp4"]);
        let master = std::fs::read(master()).unwrap();
        assert_eq!(
            std::fs::metadata(&clip.path).unwrap().len(),
            master.len() as u64 + 8
        );
        // The original is in the bin, whole.
        assert_eq!(
            std::fs::read(bin_of(&env.state).join("a.mp4")).unwrap(),
            master
        );
        // The same media, its settings cleared.
        let items = indexed(&env.state);
        assert_eq!(items.len(), 1);
        assert_eq!((items[0].id, items[0].favourite), (clip.id, true));
        assert_eq!(items[0].taken_at, clip.taken_at);
        assert_eq!(items[0].bytes, master.len() as u64 + 8);
        let saved = env.state.with_library(|library| library.edit(clip.id));
        assert_eq!(saved.unwrap().unwrap(), None);
        // The session was made on the original.
        assert!(lock(&env.state.editor).session.is_none());

        let changes = env.events.payloads(LIBRARY_CHANGED);
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0]["updated"][0]["id"], clip.id);
        let last = env.exports().pop().unwrap();
        assert_eq!(last["phase"], "done");
        assert_eq!(last["replaced"], true);
        assert_eq!(last["copy_id"], clip.id);
        assert_eq!(last["path"], serde_json::json!(clip.path));
        assert_eq!(last["error"], Value::Null);
        assert_eq!(env.toasts(), [Toast::info("Original replaced: a.mp4")]);
    }

    #[test]
    fn an_original_that_cannot_be_replaced_stays_beside_its_copy() {
        for case in ["bin", "share"] {
            let temp = tempfile::tempdir().unwrap();
            let (env, clip, edit) = setup(temp.path(), AMF_SHARED);
            let why = if case == "bin" {
                env.bin_refuses.store(true, Ordering::SeqCst);
                "in use"
            } else {
                env.state
                    .with_library(|library| library.add_share(clip.id, "fireshare", "{}", true))
                    .unwrap()
                    .unwrap();
                "it is being shared"
            };
            replace_with(&env, longer, &edit, clip.id);

            assert_eq!(
                std::fs::read(&clip.path).unwrap(),
                std::fs::read(master()).unwrap()
            );
            assert_eq!(
                files_of(clip.path.parent().unwrap()),
                ["a (edited).mp4", "a.mp4"]
            );
            assert_eq!(indexed(&env.state).len(), 2);
            let last = env.exports().pop().unwrap();
            assert_eq!(last["phase"], "done");
            assert_eq!(last["replaced"], false);
            assert_ne!(last["copy_id"], clip.id);
            let message =
                format!("a (edited).mp4 is exported, but the original wasn't replaced: {why}");
            assert_eq!(last["error"], message);
            assert_eq!(env.toasts(), [Toast::error(message)]);
        }
    }

    #[test]
    fn a_failed_or_cancelled_export_replaces_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let (env, clip, edit) = setup(temp.path(), AMF_SHARED);
        for error in [|| EditError::Cancelled, || EditError::Invalid("no".into())] {
            let fails = move |_: &Path,
                              _: &SourceInfo,
                              _: &ExportPlan,
                              _: &Path,
                              _: &AtomicBool,
                              _: &mut dyn FnMut(f32)|
                  -> Result<PathBuf, EditError> { Err(error()) };
            replace_with(&env, fails, &edit, clip.id);
            assert_eq!(files_of(clip.path.parent().unwrap()), ["a.mp4"]);
            assert!(!bin_of(&env.state).exists());
            assert!(lock(&env.state.editor).session.is_some());
        }
    }

    /// An export that says it is half done and copies the clip.
    fn quick(
        source: &Path,
        _info: &SourceInfo,
        plan: &ExportPlan,
        out_dir: &Path,
        _cancel: &AtomicBool,
        progress: &mut dyn FnMut(f32),
    ) -> Result<PathBuf, EditError> {
        progress(0.0);
        progress(0.001);
        progress(0.5);
        progress(1.0);
        let path = out_dir.join(format!("{}.mp4", plan.file_stem));
        std::fs::copy(source, &path)?;
        Ok(path)
    }

    /// An export held until the test opens it (or cancels it).
    #[derive(Default)]
    struct Gate {
        started: AtomicBool,
        open: AtomicBool,
        /// `(name, priority)` of the thread of the export.
        thread: Mutex<Option<(String, i32)>>,
    }

    impl Gate {
        fn wait_started(&self) {
            let since = Instant::now();
            while !self.started.load(Ordering::SeqCst) {
                assert!(since.elapsed() < Duration::from_secs(10), "not started");
                std::thread::sleep(Duration::from_millis(2));
            }
        }
    }

    fn gated(gate: Arc<Gate>) -> impl Exporter + 'static {
        move |source: &Path,
              info: &SourceInfo,
              plan: &ExportPlan,
              out_dir: &Path,
              cancel: &AtomicBool,
              progress: &mut dyn FnMut(f32)|
              -> Result<PathBuf, EditError> {
            let priority = priority_now();
            let name = std::thread::current().name().unwrap_or_default().to_owned();
            *lock(&gate.thread) = Some((name, priority));
            gate.started.store(true, Ordering::SeqCst);
            while !gate.open.load(Ordering::SeqCst) {
                if cancel.load(Ordering::SeqCst) {
                    return Err(EditError::Cancelled);
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            quick(source, info, plan, out_dir, cancel, progress)
        }
    }

    fn files_of(dir: &Path) -> Vec<String> {
        let mut files: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        files.sort();
        files
    }

    #[test]
    fn a_recap_runs_between_the_shares_asked_and_those_sent_alone() {
        let temp = tempfile::tempdir().unwrap();
        let (env, clip, edit) = setup(temp.path(), AMF_SHARED);
        let gate = Arc::new(Gate::default());
        export_with(&env, gated(Arc::clone(&gate)), clip.id, &edit, "a").unwrap();
        gate.wait_started();
        let order: Arc<Mutex<Vec<&str>>> = Arc::default();
        let (told, tell) = mpsc::channel();
        for (name, priority) in [
            ("auto", Priority::AutoShare),
            ("recap", Priority::Recap),
            ("hand", Priority::ManualShare),
        ] {
            let order = Arc::clone(&order);
            let app: Arc<dyn ExportEnv> = env.clone();
            if priority == Priority::Recap {
                let told = told.clone();
                let work = RecapWork {
                    name: name.into(),
                    encodes: true,
                    run: Box::new(move |_| {
                        lock(&order).push(name);
                        Ok(PathBuf::from("evening.mp4"))
                    }),
                    on_end: Box::new(move |end| told.send(end).unwrap()),
                };
                enqueue_recap(app, work).unwrap();
                continue;
            }
            let (ended, _) = mpsc::channel();
            let job = copy_job(&env, &clip, &edit, name, priority, &ended);
            let run = move |a: &Path,
                            b: &SourceInfo,
                            c: &ExportPlan,
                            d: &Path,
                            e: &AtomicBool,
                            f: &mut dyn FnMut(f32)| {
                lock(&order).push(name);
                quick(a, b, c, d, e, f)
            };
            enqueue(
                app,
                Arc::new(run),
                ExportJob {
                    on_end: None,
                    ..job
                },
            )
            .unwrap();
        }
        gate.open.store(true, Ordering::SeqCst);
        env.state.exports.join();
        assert_eq!(*lock(&order), ["hand", "recap", "auto"]);
        assert_eq!(
            tell.try_recv().unwrap(),
            JobEnd::Done(PathBuf::from("evening.mp4"))
        );
        // Nothing of it for the editor.
        assert_eq!(env.toasts().len(), 1);
    }

    #[test]
    fn a_recap_waits_for_the_buffer_and_is_cancelled_as_a_copy_is() {
        let temp = tempfile::tempdir().unwrap();
        let (env, ..) = setup(temp.path(), false);
        env.set_buffer(true);
        let (told, tell) = mpsc::channel();
        let ask = |encodes| {
            let told = told.clone();
            let work = RecapWork {
                name: "evening".into(),
                encodes,
                run: Box::new(|_| Ok(PathBuf::from("evening.gif"))),
                on_end: Box::new(move |end| told.send(end).unwrap()),
            };
            enqueue_recap(env.clone(), work).unwrap()
        };
        ask(false);
        assert!(matches!(
            tell.recv_timeout(Duration::from_secs(10)).unwrap(),
            JobEnd::Done(_)
        ));
        let running = ask(true);
        let waiting = ask(true);
        env.state.exports.cancel_job(waiting);
        assert_eq!(
            tell.recv_timeout(Duration::from_secs(10)).unwrap(),
            JobEnd::Cancelled
        );
        env.state.exports.cancel_job(running);
        assert_eq!(
            tell.recv_timeout(Duration::from_secs(10)).unwrap(),
            JobEnd::Cancelled
        );
        env.state.exports.join();
    }

    #[test]
    fn a_second_export_is_refused_while_one_runs() {
        let temp = tempfile::tempdir().unwrap();
        let (env, clip, edit) = setup(temp.path(), AMF_SHARED);
        let gate = Arc::new(Gate::default());
        export_with(&env, gated(Arc::clone(&gate)), clip.id, &edit, "a (édité)").unwrap();
        gate.wait_started();
        assert!(env.state.exports.busy());

        let second = export_with(&env, quick, clip.id, &edit, "autre").unwrap_err();
        assert_eq!(second, "An export is already running");
        assert_eq!(second, busy());

        // Its thread: named, at the lowest priority.
        let (name, priority) = lock(&gate.thread).clone().unwrap();
        assert_eq!(name, "clipper-app-export");
        assert_eq!(priority, THREAD_PRIORITY_LOWEST.0);

        gate.open.store(true, Ordering::SeqCst);
        env.state.exports.join();
        assert!(!env.state.exports.busy());
        assert_eq!(env.phases().last().unwrap(), "done");
        // Back to normal once the copy is written: it is indexed (the lock
        // of the library) and told at that priority.
        assert_eq!(*lock(&env.toast_priority), Some(THREAD_PRIORITY_NORMAL.0));
        // Free again.
        export_with(&env, quick, clip.id, &edit, "autre").unwrap();
        env.state.exports.join();
        assert_eq!(
            files_of(clip.path.parent().unwrap()),
            ["a (édité).mp4", "a.mp4", "autre.mp4"]
        );
    }

    #[test]
    fn precise_waits_for_the_buffer_when_amf_is_not_shared() {
        for amf_shared in [false, true] {
            let temp = tempfile::tempdir().unwrap();
            let (env, clip, mut edit) = setup(temp.path(), amf_shared);
            edit.quality = Quality::Precise;
            env.set_buffer(true);
            export_with(&env, quick, clip.id, &edit, "a (édité)").unwrap();
            if amf_shared {
                env.state.exports.join();
                assert_eq!(env.phases(), ["running", "running", "done"]);
                continue;
            }
            env.wait_for("waiting");
            std::thread::sleep(Duration::from_millis(50));
            assert_eq!(env.phases(), ["waiting"], "nothing while the buffer runs");
            assert_eq!(env.exports()[0]["progress"], 0.0);
            assert!(env.state.exports.busy());

            env.set_buffer(false);
            env.state.exports.join();
            assert_eq!(env.phases(), ["waiting", "running", "running", "done"]);
        }
    }

    #[test]
    fn fast_never_waits() {
        let temp = tempfile::tempdir().unwrap();
        let (env, clip, edit) = setup(temp.path(), false);
        assert_eq!(edit.quality, Quality::Fast);
        env.set_buffer(true);
        export_with(&env, quick, clip.id, &edit, "a (édité)").unwrap();
        env.state.exports.join();
        assert_eq!(env.phases(), ["running", "running", "done"]);
    }

    #[test]
    fn a_finished_export_is_indexed_and_told() {
        let temp = tempfile::tempdir().unwrap();
        let (env, clip, edit) = setup(temp.path(), AMF_SHARED);
        // The name asked, cleaned.
        export_with(&env, quick, clip.id, &edit, "  Mon clip: le meilleur ").unwrap();
        env.state.exports.join();

        let copy = clip.path.with_file_name("Mon clip le meilleur.mp4");
        assert!(copy.is_file());
        let changes = env.events.payloads(LIBRARY_CHANGED);
        assert_eq!(changes.len(), 1);
        let added: MediaItem = serde_json::from_value(changes[0]["added"][0].clone()).unwrap();
        assert_eq!(added.path, copy);
        assert_eq!(added.game, clip.game);
        assert_eq!(added.taken_at, clip.taken_at, "the date of the original");
        assert!(clip.taken_at.starts_with("2020-01-0"), "{}", clip.taken_at);
        assert_eq!(indexed(&env.state).len(), 2);

        let events = env.exports();
        assert_eq!(
            events,
            [
                serde_json::json!({ "media_id": clip.id, "phase": "running", "progress": 0.0,
                    "path": null, "copy_id": null, "error": null, "replaced": false }),
                serde_json::json!({ "media_id": clip.id, "phase": "running", "progress": 0.5,
                    "path": null, "copy_id": null, "error": null, "replaced": false }),
                serde_json::json!({ "media_id": clip.id, "phase": "done", "progress": 1.0,
                    "path": copy, "copy_id": added.id, "error": null, "replaced": false }),
            ]
        );
        assert_eq!(
            env.toasts(),
            [Toast::info("Copy exported: Mon clip le meilleur.mp4")]
        );
        assert_eq!(env.toasts()[0].title, "Captuwured");
        // The original is untouched.
        assert_eq!(
            std::fs::read(&clip.path).unwrap(),
            std::fs::read(master()).unwrap()
        );
    }

    #[test]
    fn a_name_taken_is_numbered_before_the_export_starts() {
        let temp = tempfile::tempdir().unwrap();
        let (env, clip, edit) = setup(temp.path(), AMF_SHARED);
        let dir = clip.path.parent().unwrap().to_path_buf();
        // `a.mp4` is the clip itself; a copy is being written as `a (2)`.
        std::fs::write(dir.join("a (2).mp4.part"), b"").unwrap();
        let gate = Arc::new(Gate::default());
        let stem = export_with(&env, gated(Arc::clone(&gate)), clip.id, &edit, " a ").unwrap();
        assert_eq!(stem, "a (3)", "the name the window tells while it runs");
        gate.wait_started();
        gate.open.store(true, Ordering::SeqCst);
        env.state.exports.join();
        let copy = dir.join("a (3).mp4");
        assert!(copy.is_file());
        assert_eq!(
            env.exports().last().unwrap()["path"],
            serde_json::json!(copy)
        );
        assert_eq!(env.toasts(), [Toast::info("Copy exported: a (3).mp4")]);
        // Free: as asked (cleaned).
        assert_eq!(export_with(&env, quick, clip.id, &edit, "b ").unwrap(), "b");
        env.state.exports.join();
    }

    #[test]
    fn a_name_that_cleans_to_nothing_is_refused() {
        let temp = tempfile::tempdir().unwrap();
        let (env, clip, edit) = setup(temp.path(), AMF_SHARED);
        for name in ["", "  ", "??", " . "] {
            assert_eq!(
                export_with(&env, quick, clip.id, &edit, name).unwrap_err(),
                invalid_name(),
                "{name:?}"
            );
        }
        assert_eq!(invalid_name(), "This name isn't valid");
        assert!(!env.state.exports.busy());
        assert!(env.phases().is_empty());
    }

    #[test]
    fn an_export_whose_source_vanished_fails_cleanly() {
        let temp = tempfile::tempdir().unwrap();
        let (env, clip, edit) = setup(temp.path(), AMF_SHARED);
        std::fs::remove_file(&clip.path).unwrap();
        export_with(&env, clipper_edit::export, clip.id, &edit, "a (édité)").unwrap();
        env.state.exports.join();

        assert_eq!(env.phases().last().unwrap(), "failed");
        let last = env.exports().pop().unwrap();
        let error = last["error"].as_str().unwrap();
        assert!(
            error.starts_with("Exporting a (édité).mp4 failed: "),
            "{error}"
        );
        assert!(last["path"].is_null() && last["copy_id"].is_null());
        let toasts = env.toasts();
        assert_eq!(toasts, [Toast::error(error)]);
        assert!(files_of(clip.path.parent().unwrap()).is_empty(), "no .part");
        assert!(env.events.payloads(LIBRARY_CHANGED).is_empty());
        assert!(!env.state.exports.busy());
    }

    #[test]
    fn cancel_ends_without_toast() {
        let temp = tempfile::tempdir().unwrap();
        let (env, clip, mut edit) = setup(temp.path(), false);
        let gate = Arc::new(Gate::default());
        export_with(&env, gated(Arc::clone(&gate)), clip.id, &edit, "a (édité)").unwrap();
        gate.wait_started();
        env.state.exports.cancel();
        env.state.exports.join();
        assert_eq!(env.phases(), ["running", "cancelled"]);
        assert!(env.toasts().is_empty());
        assert_eq!(files_of(clip.path.parent().unwrap()), ["a.mp4"]);

        // Cancelled while it waits for the buffer: never runs.
        edit.quality = Quality::Precise;
        env.set_buffer(true);
        let never = |_: &Path,
                     _: &SourceInfo,
                     _: &ExportPlan,
                     _: &Path,
                     _: &AtomicBool,
                     _: &mut dyn FnMut(f32)|
         -> Result<PathBuf, EditError> { panic!("started") };
        export_with(&env, never, clip.id, &edit, "a (édité)").unwrap();
        env.wait_for("waiting");
        env.state.exports.cancel();
        env.state.exports.join();
        assert_eq!(
            env.phases(),
            ["running", "cancelled", "waiting", "cancelled"]
        );
        assert!(env.toasts().is_empty());
        // Nothing runs: cancelling again does nothing.
        env.state.exports.cancel();
        assert!(!env.state.exports.busy());
    }

    #[test]
    fn closing_the_editor_does_not_stop_an_export() {
        let temp = tempfile::tempdir().unwrap();
        let (env, clip, edit) = setup(temp.path(), AMF_SHARED);
        let gate = Arc::new(Gate::default());
        export_with(&env, gated(Arc::clone(&gate)), clip.id, &edit, "a (édité)").unwrap();
        gate.wait_started();

        crate::editor::window_closed(&env.state);
        assert!(lock(&env.state.editor).session.is_none());
        gate.open.store(true, Ordering::SeqCst);
        env.state.exports.join();

        assert_eq!(env.phases().last().unwrap(), "done");
        assert!(clip.path.with_file_name("a (édité).mp4").is_file());
        assert_eq!(env.toasts(), [Toast::info("Copy exported: a (édité).mp4")]);
    }

    #[test]
    fn an_export_that_panics_fails_and_frees_its_place() {
        let temp = tempfile::tempdir().unwrap();
        let (env, clip, edit) = setup(temp.path(), AMF_SHARED);
        let boom = |_: &Path,
                    _: &SourceInfo,
                    _: &ExportPlan,
                    _: &Path,
                    _: &AtomicBool,
                    _: &mut dyn FnMut(f32)|
         -> Result<PathBuf, EditError> { panic!("boom") };
        export_with(&env, boom, clip.id, &edit, "a (édité)").unwrap();
        env.state.exports.join();
        let last = env.exports().pop().unwrap();
        assert_eq!(last["phase"], "failed");
        assert_eq!(
            last["error"],
            "Exporting a (édité).mp4 failed: the export panicked: boom"
        );
        assert_eq!(env.toasts().len(), 1);
        assert!(!env.state.exports.busy());
        export_with(&env, quick, clip.id, &edit, "a (édité)").unwrap();
        env.state.exports.join();
        assert_eq!(env.phases().last().unwrap(), "done");
    }

    #[test]
    fn quitting_cancels_the_export_and_waits_for_it() {
        let temp = tempfile::tempdir().unwrap();
        let (env, _, _) = setup(temp.path(), AMF_SHARED);
        // Nothing runs: nothing to wait for.
        assert!(env.state.exports.stop(Duration::from_secs(3)));

        // An export writing its `.part`, deleted when it is cancelled.
        let temp = tempfile::tempdir().unwrap();
        let (env, clip, edit) = setup(temp.path(), AMF_SHARED);
        let started = Arc::new(AtomicBool::new(false));
        let writing = {
            let started = Arc::clone(&started);
            move |_: &Path,
                  _: &SourceInfo,
                  plan: &ExportPlan,
                  out_dir: &Path,
                  cancel: &AtomicBool,
                  _: &mut dyn FnMut(f32)|
                  -> Result<PathBuf, EditError> {
                let part = out_dir.join(format!("{}.mp4.part", plan.file_stem));
                std::fs::write(&part, b"half a copy")?;
                started.store(true, Ordering::SeqCst);
                while !cancel.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(2));
                }
                std::fs::remove_file(&part)?;
                Err(EditError::Cancelled)
            }
        };
        export_with(&env, writing, clip.id, &edit, "a (édité)").unwrap();
        while !started.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(env.state.exports.stop(Duration::from_secs(3)));
        assert_eq!(env.phases(), ["running", "cancelled"]);
        assert_eq!(files_of(clip.path.parent().unwrap()), ["a.mp4"]);
        assert!(!env.state.exports.busy());

        // An export that does not stop in time: not waited for longer. (In
        // another app: a stopped queue takes nothing more.)
        let temp = tempfile::tempdir().unwrap();
        let (env, clip, edit) = setup(temp.path(), AMF_SHARED);
        let gate = Arc::new(Gate::default());
        let deaf = {
            let gate = Arc::clone(&gate);
            move |_: &Path,
                  _: &SourceInfo,
                  _: &ExportPlan,
                  _: &Path,
                  _: &AtomicBool,
                  _: &mut dyn FnMut(f32)|
                  -> Result<PathBuf, EditError> {
                gate.started.store(true, Ordering::SeqCst);
                while !gate.open.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(2));
                }
                Err(EditError::Cancelled)
            }
        };
        export_with(&env, deaf, clip.id, &edit, "a (édité)").unwrap();
        gate.wait_started();
        let since = Instant::now();
        assert!(!env.state.exports.stop(Duration::from_millis(50)));
        assert!(since.elapsed() < Duration::from_secs(2));
        gate.open.store(true, Ordering::SeqCst);
        let since = Instant::now();
        while env.state.exports.busy() {
            assert!(since.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// How the copies of a test ended, in order: `(name, end)`.
    type Ends = mpsc::Receiver<(String, JobEnd)>;

    /// The next end told (10 s at most).
    fn next_end(ends: &Ends) -> (String, JobEnd) {
        ends.recv_timeout(Duration::from_secs(10))
            .expect("no copy ended")
    }

    /// A share copy of the clip of [`setup`], named `stem`, written in
    /// `<temp>\shares` and not indexed; its end goes to `ends`.
    fn copy_job(
        env: &TestEnv,
        clip: &MediaItem,
        edit: &EditState,
        stem: &str,
        priority: Priority,
        ends: &mpsc::Sender<(String, JobEnd)>,
    ) -> ExportJob {
        let mut plan = editor_plan_impl(&env.state, clip.id, edit, "Original").unwrap();
        plan.file_stem = stem.to_owned();
        let info = lock(&env.state.editor)
            .session
            .as_ref()
            .unwrap()
            .clip()
            .unwrap()
            .0
            .clone();
        let out_dir = env.state.paths.dir.join("shares");
        std::fs::create_dir_all(&out_dir).unwrap();
        let (ends, name) = (ends.clone(), stem.to_owned());
        ExportJob {
            media_id: clip.id,
            source: clip.path.clone(),
            info,
            plan,
            out_dir,
            created: None,
            priority,
            index: false,
            replace: false,
            on_end: Some(Box::new(move |end| ends.send((name, end)).unwrap())),
        }
    }

    fn share(env: &Arc<TestEnv>, exporter: impl Exporter + 'static, job: ExportJob) -> JobId {
        let env: Arc<dyn ExportEnv> = Arc::clone(env) as Arc<dyn ExportEnv>;
        enqueue(env, Arc::new(exporter), job).unwrap()
    }

    /// [`quick`], the name of each copy written to `log` as it starts.
    fn logged(log: Arc<Mutex<Vec<String>>>) -> impl Exporter + 'static {
        move |source: &Path,
              info: &SourceInfo,
              plan: &ExportPlan,
              out_dir: &Path,
              cancel: &AtomicBool,
              progress: &mut dyn FnMut(f32)|
              -> Result<PathBuf, EditError> {
            lock(&log).push(plan.file_stem.clone());
            quick(source, info, plan, out_dir, cancel, progress)
        }
    }

    /// An export that must never start.
    fn never(
        _: &Path,
        _: &SourceInfo,
        _: &ExportPlan,
        _: &Path,
        _: &AtomicBool,
        _: &mut dyn FnMut(f32),
    ) -> Result<PathBuf, EditError> {
        panic!("started")
    }

    #[test]
    fn editor_jumps_ahead_of_pending_share_copies() {
        let temp = tempfile::tempdir().unwrap();
        let (env, clip, edit) = setup(temp.path(), AMF_SHARED);
        let (told, ends) = mpsc::channel();
        let log = Arc::new(Mutex::new(Vec::new()));
        let gate = Arc::new(Gate::default());
        let copy = |stem, priority| copy_job(&env, &clip, &edit, stem, priority, &told);

        share(
            &env,
            gated(Arc::clone(&gate)),
            copy("en cours", Priority::AutoShare),
        );
        gate.wait_started();
        share(
            &env,
            logged(Arc::clone(&log)),
            copy("copie", Priority::ManualShare),
        );
        // Asked last, and not refused: the copies do not hold the editor.
        let editor = logged(Arc::clone(&log));
        export_with(&env, editor, clip.id, &edit, "a (édité)").unwrap();
        assert_eq!(env.phases(), ["waiting"], "behind the copy that runs");
        assert_eq!(env.exports()[0]["media_id"], clip.id);
        assert!(lock(&log).is_empty());

        gate.open.store(true, Ordering::SeqCst);
        env.state.exports.join();
        assert_eq!(*lock(&log), ["a (édité)", "copie"]);
        assert_eq!(env.phases(), ["waiting", "running", "running", "done"]);
        assert_eq!(next_end(&ends).0, "en cours");
        assert_eq!(next_end(&ends).0, "copie");
        assert!(!env.state.exports.busy());
    }

    #[test]
    fn a_running_copy_is_never_interrupted_by_the_editor() {
        let temp = tempfile::tempdir().unwrap();
        let (env, clip, edit) = setup(temp.path(), AMF_SHARED);
        let (told, ends) = mpsc::channel();
        let gate = Arc::new(Gate::default());
        let job = copy_job(&env, &clip, &edit, "copie", Priority::AutoShare, &told);
        let shares = job.out_dir.clone();
        share(&env, gated(Arc::clone(&gate)), job);
        gate.wait_started();

        // An export of the editor asked, then cancelled: the copy goes on.
        export_with(&env, never, clip.id, &edit, "a (édité)").unwrap();
        env.state.exports.cancel();
        assert_eq!(env.phases(), ["waiting", "cancelled"]);
        // Asked again: it waits for the copy to end.
        export_with(&env, quick, clip.id, &edit, "a (édité)").unwrap();
        assert_eq!(env.phases(), ["waiting", "cancelled", "waiting"]);
        assert!(ends.try_recv().is_err(), "the copy still runs");
        assert!(!clip.path.with_file_name("a (édité).mp4").exists());

        gate.open.store(true, Ordering::SeqCst);
        env.state.exports.join();
        // Cancelled, the gated export would have said so.
        assert_eq!(
            next_end(&ends),
            ("copie".into(), JobEnd::Done(shares.join("copie.mp4")))
        );
        assert!(shares.join("copie.mp4").is_file());
        assert_eq!(env.phases().last().unwrap(), "done");
        assert!(clip.path.with_file_name("a (édité).mp4").is_file());
    }

    #[test]
    fn a_second_editor_export_is_still_refused() {
        let temp = tempfile::tempdir().unwrap();
        let (env, clip, edit) = setup(temp.path(), AMF_SHARED);
        let (told, ends) = mpsc::channel();
        let gate = Arc::new(Gate::default());
        let job = copy_job(&env, &clip, &edit, "copie", Priority::ManualShare, &told);
        share(&env, gated(Arc::clone(&gate)), job);
        gate.wait_started();

        // One export of the editor waits behind the copy: a second one is
        // refused, as while one runs.
        export_with(&env, quick, clip.id, &edit, "a (édité)").unwrap();
        let second = export_with(&env, never, clip.id, &edit, "autre").unwrap_err();
        assert_eq!(second, busy());
        assert_eq!(env.phases(), ["waiting"]);
        // A copy is never refused.
        let job = copy_job(&env, &clip, &edit, "copie 2", Priority::AutoShare, &told);
        share(&env, quick, job);

        gate.open.store(true, Ordering::SeqCst);
        env.state.exports.join();
        assert_eq!(env.phases(), ["waiting", "running", "running", "done"]);
        assert_eq!(next_end(&ends).0, "copie");
        assert_eq!(next_end(&ends).0, "copie 2");
        assert_eq!(
            files_of(clip.path.parent().unwrap()),
            ["a (édité).mp4", "a.mp4"]
        );
        // Free again.
        export_with(&env, quick, clip.id, &edit, "autre").unwrap();
        env.state.exports.join();
    }

    #[test]
    fn manual_share_copies_run_before_auto_ones() {
        let temp = tempfile::tempdir().unwrap();
        let (env, clip, edit) = setup(temp.path(), AMF_SHARED);
        let (told, ends) = mpsc::channel();
        let log = Arc::new(Mutex::new(Vec::new()));
        let gate = Arc::new(Gate::default());
        let copy = |stem, priority| copy_job(&env, &clip, &edit, stem, priority, &told);

        let first = share(
            &env,
            gated(Arc::clone(&gate)),
            copy("en cours", Priority::AutoShare),
        );
        gate.wait_started();
        let mut ids = vec![first];
        for (stem, priority) in [
            ("auto 1", Priority::AutoShare),
            ("main 1", Priority::ManualShare),
            ("auto 2", Priority::AutoShare),
            ("main 2", Priority::ManualShare),
        ] {
            ids.push(share(&env, logged(Arc::clone(&log)), copy(stem, priority)));
        }
        assert!(ids.windows(2).all(|pair| pair[0] < pair[1]), "{ids:?}");
        assert!(lock(&log).is_empty(), "one at a time");

        gate.open.store(true, Ordering::SeqCst);
        env.state.exports.join();
        // By priority, then in the order asked.
        let order = ["main 1", "main 2", "auto 1", "auto 2"];
        assert_eq!(*lock(&log), order);
        assert_eq!(next_end(&ends).0, "en cours");
        for stem in order {
            let (name, end) = next_end(&ends);
            assert_eq!(name, stem);
            assert!(matches!(end, JobEnd::Done(_)), "{end:?}");
        }
        assert!(Priority::Editor < Priority::ManualShare);
        assert!(Priority::ManualShare < Priority::Recap);
        assert!(Priority::Recap < Priority::AutoShare);
    }

    #[test]
    fn on_end_is_called_once_even_after_a_panic() {
        let temp = tempfile::tempdir().unwrap();
        let (env, clip, edit) = setup(temp.path(), AMF_SHARED);
        let (told, ends) = mpsc::channel();
        let boom = |_: &Path,
                    _: &SourceInfo,
                    _: &ExportPlan,
                    _: &Path,
                    _: &AtomicBool,
                    _: &mut dyn FnMut(f32)|
         -> Result<PathBuf, EditError> { panic!("boom") };
        let job = copy_job(&env, &clip, &edit, "boom", Priority::ManualShare, &told);
        share(&env, boom, job);
        // The queue goes on after it.
        let job = copy_job(&env, &clip, &edit, "après", Priority::AutoShare, &told);
        share(&env, quick, job);
        env.state.exports.join();
        assert_eq!(
            next_end(&ends),
            (
                "boom".into(),
                JobEnd::Failed("the export panicked: boom".into())
            )
        );
        assert_eq!(next_end(&ends).0, "après");
        assert!(ends.try_recv().is_err(), "once each");

        // An end that panics itself does not stop the queue either.
        let mut job = copy_job(&env, &clip, &edit, "fin", Priority::AutoShare, &told);
        job.on_end = Some(Box::new(|_| panic!("the end panicked")));
        share(&env, quick, job);
        let job = copy_job(&env, &clip, &edit, "ensuite", Priority::AutoShare, &told);
        share(&env, quick, job);
        env.state.exports.join();
        assert_eq!(next_end(&ends).0, "ensuite");
        assert!(!env.state.exports.busy());

        // Its thread unwinds after the export (indexing panicked…): told
        // by the guard, once.
        let id = 77;
        lock(&env.state.exports.queue).running = Some(Running {
            id,
            priority: Priority::AutoShare,
            cancel: Arc::default(),
        });
        let guard_told = told.clone();
        drop(Finish {
            env: &*env,
            id,
            media_id: clip.id,
            name: "garde.mp4".into(),
            editor: false,
            on_end: Some(Box::new(move |end| {
                guard_told.send(("garde".into(), end)).unwrap();
            })),
            ended: false,
        });
        assert_eq!(
            next_end(&ends),
            (
                "garde".into(),
                JobEnd::Failed("the export stopped unexpectedly".into())
            )
        );
        assert!(ends.try_recv().is_err());
        assert!(!env.state.exports.busy());
        // Copies: nothing for the window of the editor.
        assert!(env.exports().is_empty());
        assert!(env.toasts().is_empty());
    }

    #[test]
    fn cancel_job_removes_a_pending_job() {
        let temp = tempfile::tempdir().unwrap();
        let (env, clip, edit) = setup(temp.path(), AMF_SHARED);
        let (told, ends) = mpsc::channel();
        let gate = Arc::new(Gate::default());
        let copy = |stem, priority| copy_job(&env, &clip, &edit, stem, priority, &told);
        let running = share(
            &env,
            gated(Arc::clone(&gate)),
            copy("en cours", Priority::AutoShare),
        );
        gate.wait_started();
        let pending = share(&env, never, copy("en attente", Priority::ManualShare));
        let kept = share(&env, quick, copy("gardée", Priority::AutoShare));
        assert!(running < pending && pending < kept);

        // Pending: removed, told at once, never started.
        env.state.exports.cancel_job(pending);
        assert_eq!(next_end(&ends), ("en attente".into(), JobEnd::Cancelled));
        // The export of the editor is not one of them.
        env.state.exports.cancel();
        // Unknown, or already gone: nothing.
        env.state.exports.cancel_job(pending);
        env.state.exports.cancel_job(9999);
        assert!(ends.try_recv().is_err());
        assert!(env.state.exports.busy());

        // Running: cancelled; the queue goes on.
        env.state.exports.cancel_job(running);
        env.state.exports.join();
        assert_eq!(next_end(&ends), ("en cours".into(), JobEnd::Cancelled));
        let (name, end) = next_end(&ends);
        assert_eq!(name, "gardée");
        assert!(matches!(end, JobEnd::Done(_)), "{end:?}");
        assert!(ends.try_recv().is_err());
        assert!(env.exports().is_empty() && env.toasts().is_empty());
        let shares = env.state.paths.dir.join("shares");
        assert_eq!(files_of(&shares), ["gardée.mp4"]);
    }

    #[test]
    fn share_jobs_send_no_editor_events_and_are_indexed_only_when_asked() {
        let temp = tempfile::tempdir().unwrap();
        let (env, clip, edit) = setup(temp.path(), AMF_SHARED);
        let (told, ends) = mpsc::channel();
        let game = clip.path.parent().unwrap().to_path_buf();
        // Both beside the original, where the library would take them.
        let mut cached = copy_job(&env, &clip, &edit, "cache", Priority::AutoShare, &told);
        cached.out_dir = game.clone();
        let mut discord = copy_job(
            &env,
            &clip,
            &edit,
            "a (Discord)",
            Priority::ManualShare,
            &told,
        );
        discord.out_dir = game.clone();
        discord.index = true;
        discord.created = Some(long_ago());
        // Held until both are asked, so that they run by priority.
        let gate = Arc::new(Gate::default());
        let first = copy_job(&env, &clip, &edit, "en cours", Priority::AutoShare, &told);
        share(&env, gated(Arc::clone(&gate)), first);
        gate.wait_started();
        share(&env, quick, cached);
        share(&env, quick, discord);
        gate.open.store(true, Ordering::SeqCst);
        env.state.exports.join();

        assert_eq!(next_end(&ends).0, "en cours");
        let copy = game.join("a (Discord).mp4");
        assert_eq!(
            next_end(&ends),
            ("a (Discord)".into(), JobEnd::Done(copy.clone()))
        );
        assert_eq!(
            next_end(&ends),
            ("cache".into(), JobEnd::Done(game.join("cache.mp4")))
        );
        assert!(game.join("cache.mp4").is_file());
        // Only the copy asked to be is indexed (dated as its original).
        let changes = env.events.payloads(LIBRARY_CHANGED);
        assert_eq!(changes.len(), 1);
        let added: MediaItem = serde_json::from_value(changes[0]["added"][0].clone()).unwrap();
        assert_eq!(added.path, copy);
        assert_eq!(added.taken_at, clip.taken_at);
        assert_eq!(indexed(&env.state).len(), 2);
        // Nothing for the window of the editor, no toast.
        assert!(env.exports().is_empty());
        assert!(env.toasts().is_empty());

        // A copy that fails: its end only.
        std::fs::remove_file(&clip.path).unwrap();
        let lost = copy_job(&env, &clip, &edit, "perdue", Priority::ManualShare, &told);
        share(&env, quick, lost);
        env.state.exports.join();
        let (name, end) = next_end(&ends);
        assert_eq!(name, "perdue");
        assert!(matches!(end, JobEnd::Failed(_)), "{end:?}");
        assert!(env.exports().is_empty());
        assert!(env.toasts().is_empty());
    }

    #[test]
    fn quitting_cancels_every_job() {
        let temp = tempfile::tempdir().unwrap();
        let (env, clip, edit) = setup(temp.path(), AMF_SHARED);
        let (told, ends) = mpsc::channel();
        let gate = Arc::new(Gate::default());
        let copy = |stem, priority| copy_job(&env, &clip, &edit, stem, priority, &told);
        share(
            &env,
            gated(Arc::clone(&gate)),
            copy("en cours", Priority::ManualShare),
        );
        gate.wait_started();
        share(&env, never, copy("en attente", Priority::AutoShare));
        export_with(&env, never, clip.id, &edit, "a (édité)").unwrap();

        assert!(env.state.exports.stop(Duration::from_secs(3)));
        assert!(!env.state.exports.busy());
        let mut ended = vec![next_end(&ends), next_end(&ends)];
        ended.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(
            ended,
            [
                ("en attente".into(), JobEnd::Cancelled),
                ("en cours".into(), JobEnd::Cancelled)
            ]
        );
        assert!(ends.try_recv().is_err());
        assert_eq!(env.phases(), ["waiting", "cancelled"]);
        assert!(env.toasts().is_empty());
        assert_eq!(files_of(clip.path.parent().unwrap()), ["a.mp4"]);
    }

    #[test]
    fn nothing_is_accepted_once_the_queue_is_stopped() {
        let temp = tempfile::tempdir().unwrap();
        let (env, clip, edit) = setup(temp.path(), AMF_SHARED);
        let (told, ends) = mpsc::channel();
        // Cancelling every job does not close the queue.
        env.state.exports.cancel_all();
        let job = copy_job(&env, &clip, &edit, "avant", Priority::AutoShare, &told);
        share(&env, quick, job);
        env.state.exports.join();
        assert_eq!(next_end(&ends).0, "avant");

        assert!(env.state.exports.stop(Duration::from_secs(3)));
        // A copy asked while the app exits: refused, its end never told.
        let job = copy_job(&env, &clip, &edit, "tard", Priority::AutoShare, &told);
        let env_dyn: Arc<dyn ExportEnv> = Arc::clone(&env) as Arc<dyn ExportEnv>;
        assert_eq!(
            enqueue(env_dyn, Arc::new(never), job).unwrap_err(),
            closed()
        );
        assert_eq!(closed(), "The app is closing");
        assert!(env.state.exports.is_closed());
        // An export of the editor too.
        assert_eq!(
            export_with(&env, never, clip.id, &edit, "x").unwrap_err(),
            closed()
        );
        assert!(ends.try_recv().is_err());
        assert!(!env.state.exports.busy());
        assert!(env.phases().is_empty());
    }

    #[test]
    fn the_export_messages_follow_the_language() {
        crate::i18n::set_language("fr");
        assert_eq!(busy(), "Un export est déjà en cours");
        assert_eq!(closed(), "L'application se ferme");
        assert_eq!(
            failed("a.mp4", &"disk full"),
            "L'export de a.mp4 a échoué : disk full"
        );
        crate::i18n::set_language("en");
        assert_eq!(
            failed("a.mp4", &"disk full"),
            "Exporting a.mp4 failed: disk full"
        );
    }

    #[test]
    fn an_export_that_ends_without_a_word_is_told_failed() {
        let temp = tempfile::tempdir().unwrap();
        let (env, clip, _) = setup(temp.path(), AMF_SHARED);
        let id = 1;
        lock(&env.state.exports.queue).running = Some(Running {
            id,
            priority: Priority::Editor,
            cancel: Arc::default(),
        });
        // Its thread unwinds after the export (indexing panicked…).
        drop(Finish {
            env: &*env,
            id,
            media_id: clip.id,
            name: "a (édité).mp4".into(),
            editor: true,
            on_end: None,
            ended: false,
        });
        assert!(!env.state.exports.busy());
        let message = "Exporting a (édité).mp4 failed: the export stopped unexpectedly";
        assert_eq!(
            env.exports(),
            [
                serde_json::json!({ "media_id": clip.id, "phase": "failed", "progress": 0.0,
                "path": null, "copy_id": null, "error": message, "replaced": false })
            ]
        );
        assert_eq!(env.toasts(), [Toast::error(message)]);
    }

    #[test]
    fn only_the_clip_loaded_is_exported() {
        let temp = tempfile::tempdir().unwrap();
        let (env, clip, mut edit) = setup(temp.path(), AMF_SHARED);
        assert_eq!(
            export_with(&env, quick, clip.id + 100, &edit, "x").unwrap_err(),
            "This clip isn't open in the Editor"
        );
        // A preset of another format: the plan says why.
        edit.format = Format::VerticalBlur;
        let env_dyn: Arc<dyn ExportEnv> = Arc::clone(&env) as Arc<dyn ExportEnv>;
        let wrong = editor_export_impl(
            env_dyn,
            Arc::new(quick),
            clip.id,
            &edit,
            "Original",
            "x",
            false,
        )
        .unwrap_err();
        assert!(wrong.message.contains("Original"), "{wrong}");
        assert!(env.phases().is_empty());
    }

    #[test]
    fn the_buffer_is_paused_only_when_it_runs() {
        let toggled = AtomicBool::new(false);
        let toggle = || {
            toggled.store(true, Ordering::SeqCst);
            Ok(())
        };
        pause_buffer(&FakeBuffer(AtomicBool::new(false)), toggle).unwrap();
        assert!(!toggled.load(Ordering::SeqCst), "never started");
        pause_buffer(&FakeBuffer(AtomicBool::new(true)), toggle).unwrap();
        assert!(toggled.load(Ordering::SeqCst));
        let refused = pause_buffer(&FakeBuffer(AtomicBool::new(true)), || {
            Err("Le moteur ne tourne pas".to_string())
        });
        assert_eq!(refused.unwrap_err(), "Le moteur ne tourne pas");
    }

    #[test]
    fn the_export_event_has_these_json_names() {
        assert_eq!(EDITOR_EXPORT, "editor-export");
        let event = ExportEvent {
            media_id: 42,
            phase: ExportPhase::Done,
            progress: 1.0,
            path: Some(PathBuf::from(r"C:\Clips\Jeu\a (édité).mp4")),
            copy_id: Some(43),
            error: None,
            replaced: false,
        };
        assert_eq!(
            serde_json::to_value(event).unwrap(),
            serde_json::json!({
                "media_id": 42, "phase": "done", "progress": 1.0,
                "path": r"C:\Clips\Jeu\a (édité).mp4", "copy_id": 43, "error": null, "replaced": false
            })
        );
        let phases: Vec<Value> = [
            ExportPhase::Waiting,
            ExportPhase::Running,
            ExportPhase::Done,
            ExportPhase::Failed,
            ExportPhase::Cancelled,
        ]
        .iter()
        .map(|phase| serde_json::to_value(phase).unwrap())
        .collect();
        assert_eq!(
            phases,
            ["waiting", "running", "done", "failed", "cancelled"].map(Value::from)
        );
    }
}
