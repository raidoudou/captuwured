//! The notifications of the app, drawn by the app itself (as ShareX does)
//! instead of Windows: cards in a window of their own, at the bottom right
//! of the screen of the window in front (the game), over everything, never
//! focused (the game keeps the keyboard and the mouse).
//!
//! While the mouse is held by a game (cursor hidden, or kept inside a part
//! of the screen), the window lets every click through: a card is seen,
//! never hit by mistake. In a menu of the game or on the desktop, its
//! buttons work. The click-through is set on the window's styles directly
//! ([`click_through_style`]), never through Tauri: the window is shown by
//! the core with Win32 calls, which Tauri does not know of, and a change of
//! its flags would hide it again.
//!
//! The window (`toast-<n>`) is created at the first toast and hidden when
//! the last card goes. While a game runs it is kept, hidden: a clip every
//! few minutes does not start a WebView2 each time. Without a game, it is
//! destroyed after [`IDLE_CLOSE`] without a card (and when the game ends,
//! once it has had no card for that long): its WebView2 is released, as
//! the main window's is.
//!
//! The core does not rely on the page alone:
//! - a card added to a window that was already laid out shows it at once
//!   (its last height), the page corrects the height next;
//! - every card has an expiry of its own ([`lifetime`] plus
//!   [`EXPIRY_MARGIN`]): a page that stopped never leaves a card up;
//! - a page must lay its cards out (`toast_layout`) in time: within
//!   [`WATCHDOG_NEW`] of its window being built, within [`WATCHDOG_ALIVE`]
//!   of a card told to it afterwards. Late, its cards go to Windows
//!   notifications ([`after_watchdog`]): a new page that is only slow is
//!   kept and taken on when it answers at last; a page that answered before,
//!   or was already late once, is destroyed, and the next card creates a
//!   window again.
//!
//! A window that cannot be created hands its toasts to Windows
//! notifications too.
//!
//! While cards are shown, one thread (the worker) looks at the mouse every
//! [`CURSOR_POLL`], expires the cards and watches the page; it stops with
//! the last card. Nothing polls while the window is hidden.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use clipper_library::MediaItem;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_notification::NotificationExt;

use crate::exe_icons::ExeIcon;
use crate::state::{AppState, lock};
use crate::status::Toast;

/// The cards changed: payload, every [`ShownToast`], oldest first.
pub const TOASTS_CHANGED: &str = "toasts-changed";
/// Whether the window lets the clicks through (`true`: the mouse is held by
/// a game).
pub const TOAST_PASSIVE: &str = "toast-passive";

/// Labels of the toast windows: `toast-1`, `toast-2`… (a new one each time:
/// a window being destroyed may still hold the previous label).
const LABEL_PREFIX: &str = "toast-";
/// Width of the window, in logical pixels.
const WIDTH: f64 = 380.0;
/// Space between the window and the edges of the work area.
const MARGIN: f64 = 12.0;
/// Cards shown at once; an older one goes when another comes.
const MAX_SHOWN: usize = 3;
/// How long the window is kept, hidden, after its last card, when no game
/// runs.
const IDLE_CLOSE: Duration = Duration::from_secs(60);
/// How often the mouse is looked at while a card is shown.
const CURSOR_POLL: Duration = Duration::from_millis(100);

/// How long a card stays on screen (the page counts it, `lifetime_ms`): a
/// plain message.
pub(crate) const LIFETIME_INFO: Duration = Duration::from_millis(5_000);
/// A clip, a screenshot, a session or a game, with its actions.
pub(crate) const LIFETIME_MEDIA: Duration = Duration::from_millis(7_000);
/// An error.
pub(crate) const LIFETIME_ERROR: Duration = Duration::from_millis(10_000);
/// Beyond its lifetime, how long the core lets the page keep a card (held
/// under the mouse, going out) before removing it itself.
const EXPIRY_MARGIN: Duration = Duration::from_secs(30);
/// How long the page of a new window has to lay its first cards out, from
/// the moment the window is built (WebView2 may start slowly on a machine
/// busy with a game).
const WATCHDOG_NEW: Duration = Duration::from_secs(20);
/// How long a page that answered before has to lay out a card told to it.
/// A game may load the machine, and recreating the page builds a whole
/// WebView2 in game: not too short.
const WATCHDOG_ALIVE: Duration = Duration::from_secs(10);

/// How long a card of this kind stays on screen.
pub(crate) fn lifetime(error: bool, media: bool) -> Duration {
    if error {
        LIFETIME_ERROR
    } else if media {
        LIFETIME_MEDIA
    } else {
        LIFETIME_INFO
    }
}

/// The game a card is about.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ShownGame {
    pub name: String,
    /// The icon of its .exe, once extracted.
    pub icon: Option<ExeIcon>,
    #[serde(skip)]
    exe: Option<String>,
}

/// A card, as the page shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ShownToast {
    pub id: u64,
    pub title: String,
    pub body: String,
    pub error: bool,
    /// The clip or screenshot announced, once indexed.
    pub item: Option<MediaItem>,
    /// Announces a clip or a screenshot (its item may not be there yet).
    pub media: bool,
    /// The session announced.
    pub session: Option<String>,
    /// The executable just taken for a game, to say it is not one.
    pub not_game: Option<String>,
    /// The game recorded, or the one of the media announced.
    pub game: Option<ShownGame>,
    /// How long the card stays, in ms ([`lifetime`]).
    pub lifetime_ms: u64,
    #[serde(skip)]
    path: Option<PathBuf>,
    /// When the core removes it if the page has not.
    #[serde(skip)]
    expires: Instant,
}

impl ShownToast {
    /// Shown as a Windows notification instead of a card.
    fn tell_windows(&self, app: &AppHandle) {
        let game = self.game.as_ref().map(|game| game.name.as_str());
        system_notify(app, &self.title, game, &self.body);
    }
}

/// The cards shown. Pure logic.
#[derive(Debug, Default)]
pub(crate) struct ToastList {
    next_id: u64,
    shown: Vec<ShownToast>,
}

impl ToastList {
    /// Adds `toast`, come at `now`; the oldest card goes if there are too
    /// many. A plain message already shown is replaced, not stacked: a key
    /// pressed again and again gets one card.
    pub(crate) fn push(&mut self, toast: Toast, now: Instant) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        let media = toast.media.is_some();
        let answered = media || toast.session.is_some() || toast.not_game.is_some();
        let lifetime = lifetime(toast.error, answered);
        if !toast.error && !media && toast.session.is_none() {
            self.shown.retain(|card| {
                card.error
                    || card.media
                    || card.session.is_some()
                    || card.title != toast.title
                    || card.body != toast.body
                    || card.game.as_ref().map(|game| &game.name)
                        != toast.game.as_ref().map(|game| &game.name)
            });
        }
        self.shown.push(ShownToast {
            id,
            title: toast.title,
            body: toast.body,
            error: toast.error,
            item: None,
            media,
            session: toast.session,
            not_game: toast.not_game,
            game: toast.game.map(|game| ShownGame {
                name: game.name,
                icon: None,
                exe: game.exe,
            }),
            lifetime_ms: lifetime.as_millis() as u64,
            path: toast.media,
            expires: now + lifetime + EXPIRY_MARGIN,
        });
        if self.shown.len() > MAX_SHOWN {
            self.shown.remove(0);
        }
        id
    }

    /// The media saved at `path` was indexed: its card shows it. `false`
    /// if no card announces it.
    pub(crate) fn attach(&mut self, path: &Path, item: &MediaItem) -> bool {
        let mut changed = false;
        for card in &mut self.shown {
            if card.item.is_none() && card.path.as_deref() == Some(path) {
                card.item = Some(item.clone());
                changed = true;
            }
        }
        changed
    }

    /// Gives its icon, `icon(exe)`, to every card of a game that has none
    /// yet: `true` if any got one.
    pub(crate) fn attach_icons(&mut self, icon: impl Fn(&str) -> Option<ExeIcon>) -> bool {
        let mut changed = false;
        for game in self.shown.iter_mut().filter_map(|card| card.game.as_mut()) {
            if game.icon.is_none() {
                game.icon = game.exe.as_deref().and_then(&icon);
                changed |= game.icon.is_some();
            }
        }
        changed
    }

    /// `false` if there was no such card.
    pub(crate) fn dismiss(&mut self, id: u64) -> bool {
        let before = self.shown.len();
        self.shown.retain(|card| card.id != id);
        self.shown.len() != before
    }

    /// Removes the cards whose expiry is past at `now`: `true` if any.
    pub(crate) fn expire(&mut self, now: Instant) -> bool {
        let before = self.shown.len();
        self.shown.retain(|card| card.expires > now);
        self.shown.len() != before
    }

    pub(crate) fn cards(&self) -> Vec<ShownToast> {
        self.shown.clone()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.shown.is_empty()
    }

    fn take_all(&mut self) -> Vec<ShownToast> {
        std::mem::take(&mut self.shown)
    }
}

/// Whether the page has missed its `deadline` (`None`: nothing awaited) at
/// `now`.
pub(crate) fn watchdog_fires(deadline: Option<Instant>, now: Instant) -> bool {
    deadline.is_some_and(|at| now >= at)
}

/// What becomes of a window whose page missed its deadline; its cards go
/// to Windows notifications either way.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Late {
    /// A new page, only slow (WebView2 starting on a busy machine): kept,
    /// and taken on when it lays its cards out at last.
    Keep,
    /// A page that answered before and stopped, or late a second time:
    /// destroyed; the next card creates a new window.
    Recreate,
}

/// See [`Late`]. `laid_out`: the page answered before; `stalled`: it was
/// already late once.
pub(crate) fn after_watchdog(laid_out: bool, stalled: bool) -> Late {
    if laid_out || stalled {
        Late::Recreate
    } else {
        Late::Keep
    }
}

/// The deadline of the page once a card is told to its window at `now`.
/// Not before the window is built (its creation arms it); never later than
/// one already running, or a page that never answers would be waited for
/// as long as cards keep coming.
pub(crate) fn deadline_on_tell(
    deadline: Option<Instant>,
    built: bool,
    laid_out: bool,
    stalled: bool,
    now: Instant,
) -> Option<Instant> {
    if !built || deadline.is_some() {
        return deadline;
    }
    let budget = if laid_out || stalled {
        WATCHDOG_ALIVE
    } else {
        WATCHDOG_NEW
    };
    Some(now + budget)
}

/// What a `toast_layout` of `height` does, the core holding cards or not
/// (`list_empty`).
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct LayoutAnswer {
    /// The window is shown at that height (else hidden). Never without a
    /// card: a late layout of cards given up to Windows, or expired, would
    /// show them twice.
    pub show: bool,
    /// The page answered the cards it was told: its deadline goes. Not a
    /// height of 0 while the core holds cards: the page has not seen them
    /// yet (its `[]` may have come after them), so it is still awaited.
    pub answered: bool,
}

pub(crate) fn layout_answer(height: f64, list_empty: bool) -> LayoutAnswer {
    let tall = height.is_finite() && height > 0.0;
    LayoutAnswer {
        show: tall && !list_empty,
        answered: tall || list_empty,
    }
}

/// The extended style of the window with the clicks let through (`on`) or
/// not: `WS_EX_TRANSPARENT | WS_EX_LAYERED`, as Tauri (tao) sets them for
/// `set_ignore_cursor_events`, every other bit kept.
pub(crate) fn click_through_style(ex_style: isize, on: bool) -> isize {
    let bits = (cursor::WS_EX_TRANSPARENT | cursor::WS_EX_LAYERED) as isize;
    if on {
        ex_style | bits
    } else {
        ex_style & !bits
    }
}

/// Whether a window without a card since `idle_since` (`None`: it has
/// cards) can be destroyed at `now`: never while a game runs, which would
/// start a WebView2 at each clip.
pub(crate) fn may_close(game_running: bool, idle_since: Option<Instant>, now: Instant) -> bool {
    !game_running && idle_since.is_some_and(|at| now.saturating_duration_since(at) >= IDLE_CLOSE)
}

/// How long until a window without a card since `idle_since` may be
/// destroyed, if it may at all (no game, no card).
pub(crate) fn close_in(
    game_running: bool,
    idle_since: Option<Instant>,
    now: Instant,
) -> Option<Duration> {
    if game_running {
        return None;
    }
    idle_since.map(|at| IDLE_CLOSE.saturating_sub(now.saturating_duration_since(at)))
}

#[derive(Default)]
struct Inner {
    list: ToastList,
    /// Label of the window, from the moment its creation is decided.
    window: Option<String>,
    windows_made: u64,
    /// Its `build()` returned.
    built: bool,
    /// Its page laid its cards out at least once.
    laid_out: bool,
    /// Its page, new, missed its first deadline: kept, but not twice.
    stalled: bool,
    /// When its page must have laid the cards out (`None`: nothing
    /// awaited).
    deadline: Option<Instant>,
    /// The last height (logical pixels) the page gave, other than 0.
    last_height: f64,
    /// Since when the window has no card (`None`: it has some).
    idle_since: Option<Instant>,
    /// The worker runs (while there are cards).
    worker: bool,
    /// What the window was last set to for the mouse (`None`: to set
    /// again).
    passive: Option<bool>,
}

impl Inner {
    /// The window is no longer this one's: the next card creates another.
    fn forget_window(&mut self) -> Option<String> {
        self.built = false;
        self.laid_out = false;
        self.stalled = false;
        self.deadline = None;
        self.last_height = 0.0;
        self.passive = None;
        self.window.take()
    }
}

/// The notifications of the app (managed state).
#[derive(Default)]
pub struct Toasts {
    inner: Mutex<Inner>,
}

impl Toasts {
    fn label(&self) -> Option<String> {
        lock(&self.inner).window.clone()
    }

    pub(crate) fn cards(&self) -> Vec<ShownToast> {
        lock(&self.inner).list.cards()
    }
}

/// What [`notify`] does once its card is in.
enum Then {
    /// Create the window `label` (the page asks for the cards as it loads).
    Create(String),
    /// Tell the page; show the window at `height` if `Some`.
    Tell(Option<f64>),
}

/// Shows `toast`. Never waits for the window: callable from any thread,
/// the UI thread included.
pub fn notify(app: &AppHandle, toast: Toast) {
    let Some(toasts) = app.try_state::<Toasts>() else {
        let game = toast.game.as_ref().map(|game| game.name.as_str());
        return system_notify(app, &toast.title, game, &toast.body);
    };
    let icons_dir = icons_dir(app);
    let now = Instant::now();
    let (cards, then, label, start_worker) = {
        let mut inner = lock(&toasts.inner);
        inner.list.push(toast, now);
        // Under the lock: an icon written meanwhile is seen here, or given
        // by `icon_ready` right after.
        attach_icons(&mut inner.list, icons_dir.as_deref());
        inner.idle_since = None;
        let then = match inner.window.clone() {
            None => {
                inner.forget_window();
                inner.windows_made += 1;
                let label = format!("{LABEL_PREFIX}{}", inner.windows_made);
                inner.window = Some(label.clone());
                Then::Create(label)
            }
            // Alive: shown at once, at its last height, and its page must
            // answer.
            Some(_) => {
                inner.deadline = deadline_on_tell(
                    inner.deadline,
                    inner.built,
                    inner.laid_out,
                    inner.stalled,
                    now,
                );
                Then::Tell((inner.laid_out && inner.last_height > 0.0).then_some(inner.last_height))
            }
        };
        let start_worker = !inner.worker;
        inner.worker = true;
        (inner.list.cards(), then, inner.window.clone(), start_worker)
    };
    let Some(label) = label else { return };
    match then {
        // Created off this thread: creating a WebView2 window from the UI
        // thread deadlocks.
        Then::Create(label) => {
            let app = app.clone();
            crate::spawn("clipper-app-toast-window", move || create(&app, &label));
        }
        Then::Tell(height) => {
            emit_cards(app, &label, &cards);
            if let Some(height) = height {
                place(app, &label, height);
            }
        }
    }
    if start_worker {
        let app = app.clone();
        crate::spawn("clipper-app-toast-worker", move || worker(&app));
    }
}

/// The library indexed the media saved at `path`: its card, if shown,
/// gets its thumbnail and its actions.
pub fn media_indexed(app: &AppHandle, path: &Path, item: &MediaItem) {
    let Some(toasts) = app.try_state::<Toasts>() else {
        return;
    };
    let (cards, label) = {
        let mut inner = lock(&toasts.inner);
        if !inner.list.attach(path, item) {
            return;
        }
        (inner.list.cards(), inner.window.clone())
    };
    if let Some(label) = label {
        emit_cards(app, &label, &cards);
    }
}

/// The folder of the icons of the games ([`crate::exe_icons`]).
fn icons_dir(app: &AppHandle) -> Option<PathBuf> {
    app.try_state::<AppState>()
        .map(|state| crate::exe_icons::icons_dir(&state))
}

/// The cards of `list` get the icons kept in `dir`: `true` if any changed.
fn attach_icons(list: &mut ToastList, dir: Option<&Path>) -> bool {
    dir.is_some_and(|dir| list.attach_icons(|exe| crate::exe_icons::icon_of(dir, exe)))
}

/// The icon of a game was just extracted: its card, if shown, gets it.
pub fn icon_ready(app: &AppHandle) {
    let Some(toasts) = app.try_state::<Toasts>() else {
        return;
    };
    let dir = icons_dir(app);
    let (cards, label) = {
        let mut inner = lock(&toasts.inner);
        if !attach_icons(&mut inner.list, dir.as_deref()) {
            return;
        }
        (inner.list.cards(), inner.window.clone())
    };
    if let Some(label) = label {
        emit_cards(app, &label, &cards);
    }
}

/// A game started or stopped. Stopped, a window without a card is
/// destroyed once it has had none for [`IDLE_CLOSE`].
pub fn game_changed(app: &AppHandle) {
    let Some(toasts) = app.try_state::<Toasts>() else {
        return;
    };
    let game = game_running(app);
    let idle_since = {
        let inner = lock(&toasts.inner);
        if inner.window.is_none() {
            return;
        }
        inner.idle_since
    };
    if let Some(delay) = close_in(game, idle_since, Instant::now()) {
        schedule_close(app, delay);
    }
}

/// Whether a game runs, as the engine last told.
fn game_running(app: &AppHandle) -> bool {
    app.try_state::<AppState>()
        .is_some_and(|state| state.host.status().game_exe.is_some())
}

fn emit_cards(app: &AppHandle, label: &str, cards: &[ShownToast]) {
    if let Err(e) = app.emit_to(label, TOASTS_CHANGED, cards) {
        tracing::warn!("{TOASTS_CHANGED} not sent: {e}");
    }
}

/// A Windows notification, when the app cannot draw its own: the game on a
/// line of its own. Silent: the sound is the engine's.
fn system_notify(app: &AppHandle, title: &str, game: Option<&str>, body: &str) {
    let body = match game {
        Some(game) => format!("{game}\n{body}"),
        None => body.to_string(),
    };
    let shown = app.notification().builder().title(title).body(body).show();
    if let Err(e) = shown {
        tracing::warn!("toast not shown: {e}");
    }
}

/// Creates the window `label`, hidden until its page lays its cards out
/// (`toast_layout`). Built, its page has [`WATCHDOG_NEW`] to do so. On
/// failure the cards go to Windows notifications. A window no longer
/// wanted once built (another took its place meanwhile) is destroyed.
fn create(app: &AppHandle, label: &str) {
    let built = WebviewWindowBuilder::new(app, label, WebviewUrl::App("toast.html".into()))
        .title(crate::i18n::tr("toast.window_title", &[]))
        .inner_size(WIDTH, 100.0)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .focused(false)
        .focusable(false)
        .visible(false)
        .build();
    let Some(toasts) = app.try_state::<Toasts>() else {
        return;
    };
    match built {
        Ok(window) => {
            let wanted = {
                let mut inner = lock(&toasts.inner);
                let wanted = inner.window.as_deref() == Some(label);
                if wanted {
                    inner.built = true;
                    if !inner.laid_out && !inner.list.is_empty() && inner.deadline.is_none() {
                        inner.deadline = Some(Instant::now() + WATCHDOG_NEW);
                    }
                }
                wanted
            };
            if !wanted && let Err(e) = window.destroy() {
                tracing::warn!("toast window not destroyed: {e}");
            }
        }
        Err(e) => {
            tracing::error!("toast window not created: {e}");
            let cards = {
                let mut inner = lock(&toasts.inner);
                if inner.window.as_deref() != Some(label) {
                    return;
                }
                inner.forget_window();
                inner.idle_since = None;
                inner.list.take_all()
            };
            for card in cards {
                card.tell_windows(app);
            }
        }
    }
}

fn destroy(app: &AppHandle, label: &str) {
    if let Some(window) = app.get_webview_window(label)
        && let Err(e) = window.destroy()
    {
        tracing::warn!("toast window not destroyed: {e}");
    }
}

/// While the toast window has cards: lets the clicks through whenever the
/// mouse is held by a game (and tells the page), removes the cards past
/// their expiry, and falls back on Windows notifications when the page is
/// late ([`after_watchdog`]). Follows the window of the moment (a new one
/// may replace one given up).
fn worker(app: &AppHandle) {
    let Some(toasts) = app.try_state::<Toasts>() else {
        return;
    };
    loop {
        // Read of Windows before the lock: nothing waits under it.
        let captured = cursor::captured();
        let now = Instant::now();
        let mut expired = None;
        let tell_passive;
        let label;
        {
            let mut inner = lock(&toasts.inner);
            let Some(current) = inner.window.clone() else {
                inner.worker = false;
                return;
            };
            label = current;
            if watchdog_fires(inner.deadline, now) {
                let late = after_watchdog(inner.laid_out, inner.stalled);
                let cards = inner.list.take_all();
                inner.worker = false;
                inner.idle_since = Some(now);
                inner.deadline = None;
                let gone = match late {
                    Late::Keep => {
                        inner.stalled = true;
                        None
                    }
                    Late::Recreate => inner.forget_window(),
                };
                drop(inner);
                tracing::warn!(
                    "toast window {label}: its page did not answer ({late:?}), Windows \
                     notifications instead"
                );
                // The window first: should the page answer now, it has
                // nothing left to show (and a late layout of the cards is
                // hidden, the list being empty: `layout_answer`), before
                // they go to Windows.
                match gone {
                    Some(gone) => destroy(app, &gone),
                    None => {
                        emit_cards(app, &label, &[]);
                        hide(app, &label);
                        schedule_close(app, IDLE_CLOSE);
                    }
                }
                for card in cards {
                    card.tell_windows(app);
                }
                return;
            }
            if inner.list.expire(now) {
                expired = Some(inner.list.cards());
            }
            if inner.list.is_empty() {
                inner.worker = false;
                inner.idle_since = Some(now);
                inner.deadline = None;
                drop(inner);
                // Gone by expiry: the page did not dismiss them.
                if let Some(cards) = expired {
                    emit_cards(app, &label, &cards);
                    hide(app, &label);
                }
                schedule_close(app, IDLE_CLOSE);
                return;
            }
            tell_passive = (inner.built && inner.passive != Some(captured)).then(|| {
                inner.passive = Some(captured);
                captured
            });
        }
        if let Some(cards) = expired {
            emit_cards(app, &label, &cards);
        }
        if let Some(passive) = tell_passive {
            if on_window(app, &label, move |hwnd| {
                cursor::set_click_through(hwnd, passive)
            }) {
                let _ = app.emit_to(label.as_str(), TOAST_PASSIVE, passive);
            } else {
                // Not there (yet): set again at the next look.
                lock(&toasts.inner).passive = None;
            }
        }
        std::thread::sleep(CURSOR_POLL);
    }
}

/// In `delay`, destroys the window if it still has no card and no game
/// runs ([`may_close`]).
fn schedule_close(app: &AppHandle, delay: Duration) {
    let app = app.clone();
    crate::spawn("clipper-app-toast-idle", move || {
        std::thread::sleep(delay);
        close_if_idle(&app);
    });
}

fn close_if_idle(app: &AppHandle) {
    let Some(toasts) = app.try_state::<Toasts>() else {
        return;
    };
    // Read before the lock of the toasts: never both held.
    let game = game_running(app);
    let label = {
        let mut inner = lock(&toasts.inner);
        if !(inner.list.is_empty() && may_close(game, inner.idle_since, Instant::now())) {
            return;
        }
        inner.idle_since = None;
        inner.forget_window()
    };
    if let Some(label) = label {
        destroy(app, &label);
    }
}

/// The toast window of `app` that `window` is, if it is one.
fn own_window(app: &AppHandle, window: &WebviewWindow) -> bool {
    app.try_state::<Toasts>()
        .and_then(|toasts| toasts.label())
        .is_some_and(|label| label == window.label())
}

/// `toast_list`: the cards, for the page as it loads.
pub(crate) fn toast_list_impl(app: &AppHandle) -> Vec<ShownToast> {
    app.try_state::<Toasts>()
        .map(|toasts| toasts.cards())
        .unwrap_or_default()
}

/// `toast_dismiss`: the card `id` goes (its time is up, or it was closed).
/// The last one gone, the worker stops and plans the close of the window.
pub(crate) fn toast_dismiss_impl(app: &AppHandle, id: u64) {
    let Some(toasts) = app.try_state::<Toasts>() else {
        return;
    };
    let (cards, label) = {
        let mut inner = lock(&toasts.inner);
        if !inner.list.dismiss(id) {
            return;
        }
        (inner.list.cards(), inner.window.clone())
    };
    if let Some(label) = label {
        emit_cards(app, &label, &cards);
    }
}

/// `toast_layout`: the cards of the page take `height` logical pixels (0:
/// none). The page answered: nothing is awaited of it any more (a late new
/// page is taken on here). The window takes that height at the bottom right
/// of the work area of the screen in front, and is shown without taking
/// the focus.
pub(crate) fn toast_layout_impl(app: &AppHandle, window: &WebviewWindow, height: f64) {
    if !own_window(app, window) {
        return;
    }
    let Some(toasts) = app.try_state::<Toasts>() else {
        return;
    };
    let shown = {
        let mut inner = lock(&toasts.inner);
        let answer = layout_answer(height, inner.list.is_empty());
        if !inner.laid_out {
            inner.laid_out = true;
            // Its page listens now: the mouse is told again.
            inner.passive = None;
        }
        if answer.answered {
            inner.stalled = false;
            inner.deadline = None;
        }
        if answer.show {
            inner.last_height = height;
        }
        answer.show
    };
    if shown {
        place(app, window.label(), height);
    } else {
        hide(app, window.label());
    }
}

/// On the UI thread: the window `label` takes `height` logical pixels at
/// the bottom right of the work area of the screen in front, over every
/// other window, shown without taking the focus.
fn place(app: &AppHandle, label: &str, height: f64) {
    on_window(app, label, move |hwnd| {
        let screen = cursor::front_work_area();
        let scale = screen.scale;
        let (w, h) = (
            (WIDTH * scale).round() as i32,
            (height * scale).round() as i32,
        );
        let margin = (MARGIN * scale).round() as i32;
        cursor::show_at(
            hwnd,
            screen.right - w - margin,
            screen.bottom - h - margin,
            w,
            h,
        );
    });
}

/// On the UI thread: hides the window `label`.
fn hide(app: &AppHandle, label: &str) {
    on_window(app, label, cursor::hide);
}

/// Runs `work` on the window `label` (its handle), on the UI thread that
/// owns it: never waits there for a window of another thread. `false` if
/// the window is not there (not built yet, or gone).
fn on_window(app: &AppHandle, label: &str, work: impl FnOnce(isize) + Send + 'static) -> bool {
    let Some(window) = app.get_webview_window(label) else {
        return false;
    };
    let Ok(hwnd) = window.hwnd() else {
        return false;
    };
    let hwnd = hwnd.0 as isize;
    if let Err(e) = app.run_on_main_thread(move || work(hwnd)) {
        tracing::warn!("toast window not changed: {e}");
        return false;
    }
    true
}

/// What is read of Windows: the mouse, the screen in front, and the window
/// shown without activation.
mod cursor {
    use windows::Win32::Foundation::{HWND, POINT, RECT};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, MONITORINFO,
        MonitorFromPoint, MonitorFromWindow,
    };
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows::Win32::UI::WindowsAndMessaging::{
        CURSOR_SHOWING, CURSORINFO, GWL_EXSTYLE, GetClipCursor, GetCursorInfo, GetForegroundWindow,
        GetWindowLongPtrW, HWND_TOPMOST, SW_HIDE, SW_SHOWNOACTIVATE, SWP_FRAMECHANGED,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos,
        ShowWindow,
    };

    /// The extended styles of a window that lets the clicks through.
    pub(super) const WS_EX_TRANSPARENT: u32 =
        windows::Win32::UI::WindowsAndMessaging::WS_EX_TRANSPARENT.0;
    pub(super) const WS_EX_LAYERED: u32 = windows::Win32::UI::WindowsAndMessaging::WS_EX_LAYERED.0;

    /// Lets the clicks through the window (on) or not, on its extended
    /// style ([super::click_through_style]). On the thread of the window.
    pub(super) fn set_click_through(hwnd: isize, on: bool) {
        let hwnd = HWND(hwnd as *mut core::ffi::c_void);
        // SAFETY: hwnd is a window of this process (a destroyed one only
        // makes the calls fail).
        unsafe {
            let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let wanted = super::click_through_style(style, on);
            if wanted != style {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, wanted);
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
        }
    }

    /// Whether the mouse is held by a program (a game in play): the cursor
    /// is hidden, or kept inside a part of its screen.
    pub(super) fn captured() -> bool {
        let mut info = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: `info` is a CURSORINFO with its size set.
        if unsafe { GetCursorInfo(&mut info) }.is_ok() && info.flags.0 & CURSOR_SHOWING.0 == 0 {
            return true;
        }
        let mut clip = RECT::default();
        // SAFETY: `clip` is a valid RECT.
        if unsafe { GetClipCursor(&mut clip) }.is_err() {
            return false;
        }
        // Without a clip, the clip is the whole virtual screen, which covers
        // the screen the cursor is on.
        let centre = POINT {
            x: (clip.left + clip.right) / 2,
            y: (clip.top + clip.bottom) / 2,
        };
        // SAFETY: no precondition.
        let monitor = unsafe { MonitorFromPoint(centre, MONITOR_DEFAULTTONEAREST) };
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: `info` is a MONITORINFO with its size set.
        if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
            return false;
        }
        let screen = info.rcMonitor;
        !(clip.left <= screen.left
            && clip.top <= screen.top
            && clip.right >= screen.right
            && clip.bottom >= screen.bottom)
    }

    /// The work area (screen minus taskbar) of the screen of the window in
    /// front, in physical pixels, with its scale.
    pub(super) struct WorkArea {
        pub right: i32,
        pub bottom: i32,
        pub scale: f64,
    }

    pub(super) fn front_work_area() -> WorkArea {
        // SAFETY: no precondition; a null window gives the primary screen.
        let monitor = unsafe { MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY) };
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: `info` is a MONITORINFO with its size set.
        let _ = unsafe { GetMonitorInfoW(monitor, &mut info) };
        let (mut dpi_x, mut dpi_y) = (96, 96);
        // SAFETY: valid out pointers.
        let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };
        WorkArea {
            right: info.rcWork.right,
            bottom: info.rcWork.bottom,
            scale: f64::from(dpi_x.max(96)) / 96.0,
        }
    }

    /// Places the window at (`x`, `y`), `w` × `h` physical pixels, and
    /// shows it over every other one, without activating it. On the thread
    /// of the window.
    pub(super) fn show_at(hwnd: isize, x: i32, y: i32, w: i32, h: i32) {
        let hwnd = HWND(hwnd as *mut core::ffi::c_void);
        // SAFETY: `hwnd` is a window of this process (a destroyed one only
        // makes the calls fail).
        unsafe {
            // Position first: on a screen of another scale, the size is then
            // set in the right one.
            let flags = SWP_NOACTIVATE | SWP_NOZORDER;
            let _ = SetWindowPos(hwnd, None, x, y, 0, 0, flags | SWP_NOSIZE);
            let _ = SetWindowPos(hwnd, None, 0, 0, w, h, flags | SWP_NOMOVE);
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    /// Hides the window. On the thread of the window.
    pub(super) fn hide(hwnd: isize) {
        let hwnd = HWND(hwnd as *mut core::ffi::c_void);
        // SAFETY: `hwnd` is a window of this process (a destroyed one only
        // makes the call fail).
        let _ = unsafe { ShowWindow(hwnd, SW_HIDE) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toast(title: &str) -> Toast {
        Toast::info(title)
    }

    #[test]
    fn cards_come_in_order_and_the_oldest_goes_beyond_the_limit() {
        let mut list = ToastList::default();
        let now = Instant::now();
        let ids: Vec<u64> = (0..MAX_SHOWN + 1)
            .map(|i| list.push(toast(&i.to_string()), now))
            .collect();
        let shown: Vec<u64> = list.cards().iter().map(|c| c.id).collect();
        assert_eq!(shown, ids[1..]);
        assert!(list.dismiss(ids[2]));
        assert!(!list.dismiss(ids[2]));
        assert!(!list.dismiss(ids[0]), "already gone");
        assert_eq!(list.cards().len(), MAX_SHOWN - 1);
    }

    #[test]
    fn a_plain_message_shown_again_replaces_its_card() {
        let mut list = ToastList::default();
        let now = Instant::now();
        list.push(toast("Saving the clip…"), now);
        list.push(toast("other"), now);
        let again = list.push(toast("Saving the clip…"), now);
        let shown: Vec<_> = list.cards().into_iter().map(|c| (c.id, c.body)).collect();
        assert_eq!(shown.len(), 2, "{shown:?}");
        assert_eq!(shown[1], (again, "Saving the clip…".to_string()));
        // Two errors are two failures.
        list.push(Toast::error("boom"), now);
        list.push(Toast::error("boom"), now);
        assert_eq!(list.cards().iter().filter(|c| c.error).count(), 2);
    }

    #[test]
    fn a_media_card_gets_its_item_once_indexed() {
        let mut list = ToastList::default();
        let path = Path::new(r"X:\Captures\Game\clip.mp4");
        let mut saved = Toast::info("Clip saved");
        saved.media = Some(path.to_path_buf());
        list.push(toast("other"), Instant::now());
        let id = list.push(saved, Instant::now());
        let card = |list: &ToastList| list.cards().into_iter().find(|c| c.id == id).unwrap();
        assert!(card(&list).media);
        assert_eq!(card(&list).item, None);

        let item = MediaItem {
            id: 7,
            path: path.to_path_buf(),
            name: "clip.mp4".into(),
            game: "Game".into(),
            kind: clipper_library::MediaKind::Clip,
            taken_at: "2026-12-14 18:00:00".into(),
            duration_ms: Some(30_000),
            bytes: 1,
            width: None,
            height: None,
            hdr: false,
            upload_status: Default::default(),
            share_url: None,
            mtime_ms: 1,
            favourite: false,
        };
        assert!(!list.attach(Path::new(r"X:\other.mp4"), &item));
        assert!(list.attach(path, &item));
        assert_eq!(card(&list).item.map(|i| i.id), Some(7));
        assert!(!list.attach(path, &item), "already attached");
    }

    #[test]
    fn the_page_gets_no_path_and_the_lifetime() {
        let mut list = ToastList::default();
        list.push(Toast::error("boom"), Instant::now());
        let json = serde_json::to_value(list.cards()).unwrap();
        assert_eq!(
            json,
            serde_json::json!([{
                "id": 1, "title": "Captuwured: error", "body": "boom",
                "error": true, "item": null, "media": false, "session": null, "not_game": null,
                "game": null, "lifetime_ms": 10_000
            }])
        );
    }

    #[test]
    fn a_card_gets_the_icon_of_its_game_once_extracted() {
        let buffer = |name: &str, exe: Option<&str>| Toast {
            game: Some(crate::status::ToastGame {
                name: name.into(),
                exe: exe.map(str::to_string),
            }),
            ..toast("The last 120 s are kept")
        };
        let mut list = ToastList::default();
        let now = Instant::now();
        list.push(buffer("Doom", Some("doom.exe")), now);
        // The same words for another game: another card.
        list.push(buffer("Unknown", None), now);
        assert_eq!(list.cards().len(), 2);
        assert!(!list.attach_icons(|_| None), "not extracted yet");
        let icon = |exe: &str| {
            Some(ExeIcon {
                key: exe.into(),
                mtime_ms: 3,
            })
        };
        assert!(list.attach_icons(icon));
        assert!(!list.attach_icons(icon), "already there");
        let games: Vec<_> = list
            .cards()
            .iter()
            .map(|card| serde_json::to_value(&card.game).unwrap())
            .collect();
        assert_eq!(
            games,
            [
                serde_json::json!({"name": "Doom", "icon": {"key": "doom.exe", "mtime_ms": 3}}),
                serde_json::json!({"name": "Unknown", "icon": null}),
            ]
        );
    }

    #[test]
    fn lifetimes_are_those_of_the_page() {
        // ToastCard.svelte counts `lifetime_ms`: 5 s, 7 s for a media,
        // 10 s for an error (an error with a media stays as an error).
        assert_eq!(lifetime(false, false), Duration::from_secs(5));
        assert_eq!(lifetime(false, true), Duration::from_secs(7));
        assert_eq!(lifetime(true, false), Duration::from_secs(10));
        assert_eq!(lifetime(true, true), Duration::from_secs(10));
    }

    #[test]
    fn a_card_expires_after_its_lifetime_and_the_margin_only() {
        let mut list = ToastList::default();
        let t0 = Instant::now();
        let info = list.push(toast("info"), t0);
        let error = list.push(Toast::error("boom"), t0);
        let ids = |list: &ToastList| list.cards().iter().map(|c| c.id).collect::<Vec<_>>();

        assert!(!list.expire(t0 + LIFETIME_INFO), "the page counts first");
        assert!(!list.expire(t0 + LIFETIME_INFO + EXPIRY_MARGIN - Duration::from_millis(1)));
        assert!(list.expire(t0 + LIFETIME_INFO + EXPIRY_MARGIN));
        assert_eq!(ids(&list), [error]);
        assert!(
            !list.expire(t0 + LIFETIME_INFO + EXPIRY_MARGIN),
            "already gone"
        );
        assert!(list.expire(t0 + LIFETIME_ERROR + EXPIRY_MARGIN));
        assert!(list.is_empty());
        assert_ne!(info, error);
    }

    #[test]
    fn the_watchdog_fires_only_past_its_deadline() {
        let t0 = Instant::now();
        assert!(!watchdog_fires(None, t0 + WATCHDOG_NEW), "nothing awaited");
        assert!(!watchdog_fires(Some(t0), t0 - Duration::from_millis(1)));
        assert!(watchdog_fires(Some(t0), t0));
        assert!(watchdog_fires(Some(t0), t0 + WATCHDOG_ALIVE));
    }

    #[test]
    fn the_deadline_starts_once_built_and_is_never_pushed_back() {
        let t0 = Instant::now();
        let later = t0 + Duration::from_secs(3);
        // Not built: the creation arms it.
        assert_eq!(deadline_on_tell(None, false, false, false, t0), None);
        // A new page, built: the long budget; one that answered or was
        // late once: the short one.
        assert_eq!(
            deadline_on_tell(None, true, false, false, t0),
            Some(t0 + WATCHDOG_NEW)
        );
        assert_eq!(
            deadline_on_tell(None, true, true, false, t0),
            Some(t0 + WATCHDOG_ALIVE)
        );
        assert_eq!(
            deadline_on_tell(None, true, false, true, t0),
            Some(t0 + WATCHDOG_ALIVE)
        );
        // Cards keep coming: the deadline running stays.
        let running = Some(t0 + WATCHDOG_ALIVE);
        assert_eq!(deadline_on_tell(running, true, true, false, later), running);
    }

    #[test]
    fn a_layout_never_shows_a_window_without_cards() {
        // Cards given up to Windows or expired: a late layout hides, and
        // the page has answered.
        let late = layout_answer(120.0, true);
        assert_eq!(
            late,
            LayoutAnswer {
                show: false,
                answered: true
            }
        );
        assert_eq!(
            layout_answer(120.0, false),
            LayoutAnswer {
                show: true,
                answered: true
            }
        );
        assert_eq!(
            layout_answer(0.0, true),
            LayoutAnswer {
                show: false,
                answered: true
            }
        );
        assert!(!layout_answer(f64::NAN, false).show);
    }

    #[test]
    fn an_empty_layout_while_cards_wait_keeps_the_page_awaited() {
        // Its `[]` came after a card it has not drawn yet: still awaited.
        assert_eq!(
            layout_answer(0.0, false),
            LayoutAnswer {
                show: false,
                answered: false
            }
        );
    }

    #[test]
    fn a_slow_new_page_is_kept_once_a_stopped_one_recreated() {
        assert_eq!(after_watchdog(false, false), Late::Keep);
        assert_eq!(after_watchdog(false, true), Late::Recreate, "late twice");
        assert_eq!(after_watchdog(true, false), Late::Recreate, "stopped");
    }

    #[test]
    fn click_through_sets_and_clears_only_its_two_bits() {
        let bits = (cursor::WS_EX_TRANSPARENT | cursor::WS_EX_LAYERED) as isize;
        // Other bits, whatever the window holds, are kept: here
        // WS_EX_NOACTIVATE (`focusable(false)`), WS_EX_TOPMOST
        // (`always_on_top`) and WS_EX_WINDOWEDGE.
        let others: isize = 0x0800_0000 | 0x0000_0008 | 0x0000_0100;
        assert_eq!(cursor::WS_EX_TRANSPARENT, 0x20);
        assert_eq!(cursor::WS_EX_LAYERED, 0x8_0000);
        assert_eq!(click_through_style(others, true), others | bits);
        assert_eq!(click_through_style(others | bits, false), others);
        assert_eq!(click_through_style(others | bits, true), others | bits);
        assert_eq!(click_through_style(others, false), others);
    }

    #[test]
    fn the_window_is_kept_while_a_game_runs() {
        let t0 = Instant::now();
        let later = t0 + IDLE_CLOSE;
        assert!(may_close(false, Some(t0), later));
        assert!(!may_close(true, Some(t0), later), "a game runs");
        assert!(!may_close(false, None, later), "it has cards");
        assert!(!may_close(
            false,
            Some(t0),
            later - Duration::from_millis(1)
        ));
    }

    #[test]
    fn the_end_of_a_game_plans_the_close_of_an_idle_window() {
        let t0 = Instant::now();
        assert_eq!(close_in(true, Some(t0), t0 + IDLE_CLOSE), None);
        assert_eq!(close_in(false, None, t0), None, "it has cards");
        assert_eq!(
            close_in(false, Some(t0), t0 + IDLE_CLOSE * 2),
            Some(Duration::ZERO),
            "idle long enough: now"
        );
        assert_eq!(
            close_in(false, Some(t0), t0 + Duration::from_secs(20)),
            Some(IDLE_CLOSE - Duration::from_secs(20))
        );
    }
}
