//! Game detection: which game is running, from the foreground window, one
//! poll per second. Never anything injected into the game; its process is
//! only asked the path of its executable ([`process_path`]).

pub mod classify;
pub mod lists;
pub mod probe;
pub mod stores;

use std::collections::HashMap;
use std::time::{Duration, Instant};

pub use classify::{Verdict, WindowFacts, classify, covers};
pub use lists::{GameLists, builtin_exclusions, builtin_games, clean_game_name, detected_name};
pub use probe::{
    GpuUsage, ProgramWindow, foreground_facts, main_window_of, process_path, product_name,
    visible_programs, window_title,
};
pub use stores::{Origin, store_name};

use crate::audio::process::snapshot;

/// A running game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedGame {
    pub pid: u32,
    /// Executable file name, without its path.
    pub exe: String,
    /// Name of the game: [`GameLists::display_name`].
    pub name: String,
    /// The game's window. After the window is destroyed this is still the
    /// old handle, until [`GameEvent::WindowChanged`].
    pub hwnd: isize,
}

/// What changed since the previous poll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameEvent {
    Started(DetectedGame),
    /// The game's process ended, or another game took the foreground.
    Stopped(DetectedGame),
    /// The game has a new window (it recreated it); `hwnd` is the new one.
    WindowChanged(DetectedGame),
}

/// Follows the current game from one poll to the next. Pure logic: the
/// caller brings what it observed.
#[derive(Debug, Default)]
pub struct GameTracker {
    current: Option<DetectedGame>,
    /// Another game in front of the current one, and since when.
    challenger: Option<(u32, Instant)>,
}

/// How long another game must stay in front of the current one, still
/// running, to take its place: an overlay or a companion app taken for a game
/// and looked at for a moment must not cut the recording.
const TAKEOVER_DELAY: Duration = Duration::from_secs(10);

impl GameTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// The game being followed.
    pub fn current(&self) -> Option<&DetectedGame> {
        self.current.as_ref()
    }

    /// One poll.
    ///
    /// - `foreground`: the foreground window, and whether it is a game's.
    /// - `alive(pid)`: whether the process still runs.
    /// - `window_of(pid)`: the window to follow for that process; it must
    ///   keep giving the window already followed while that one exists.
    ///
    /// A game stays the current one while its process lives: in the
    /// background, minimized, or with its window gone (a crash closes the
    /// window before the process ends; a display mode change recreates
    /// it). It only stops when its process ends, when the user excludes it,
    /// or when another game stays in the foreground for [`TAKEOVER_DELAY`].
    pub fn tick(
        &mut self,
        now: Instant,
        foreground: Option<(WindowFacts, bool)>,
        alive: &dyn Fn(u32) -> bool,
        window_of: &dyn Fn(u32) -> Option<isize>,
        lists: &GameLists,
    ) -> Vec<GameEvent> {
        let mut events = Vec::new();
        let front_game = foreground
            .filter(|(_, is_game)| *is_game)
            .map(|(facts, _)| facts);

        self.challenger = match (&self.current, &front_game) {
            (Some(game), Some(front)) if front.pid != game.pid => self
                .challenger
                .filter(|(pid, _)| *pid == front.pid)
                .or(Some((front.pid, now))),
            _ => None,
        };
        let replaced = self
            .challenger
            .is_some_and(|(_, since)| now.duration_since(since) >= TAKEOVER_DELAY);

        if let Some(game) = &mut self.current {
            if replaced || !alive(game.pid) || lists.is_excluded(&game.exe) {
                events.extend(self.current.take().map(GameEvent::Stopped));
            } else if let Some(hwnd) = window_of(game.pid)
                && hwnd != game.hwnd
            {
                game.hwnd = hwnd;
                events.push(GameEvent::WindowChanged(game.clone()));
            }
        }
        if self.current.is_none()
            && let Some(facts) = front_game
        {
            let game = DetectedGame {
                pid: facts.pid,
                name: lists.display_name(&facts.exe),
                exe: facts.exe,
                hwnd: facts.hwnd,
            };
            events.push(GameEvent::Started(game.clone()));
            self.current = Some(game);
            self.challenger = None;
        }
        events
    }
}

/// 3D use, in percent, from which a full-screen window is a game's.
const GPU_GAME_THRESHOLD: f64 = 1.0;
/// Consecutive readings at or above the threshold that make a game.
const GPU_READINGS: u32 = 2;
/// Readings closer than this are not taken: the detector polls once per
/// second, and a rate over a shorter time means little.
const MIN_READING_INTERVAL: Duration = Duration::from_millis(900);
/// How long "not a game" is kept for a process before measuring again.
const NOT_GAME_TTL: Duration = Duration::from_secs(30);

/// A candidate being measured.
#[derive(Debug)]
struct Pending {
    pid: u32,
    last_reading: Instant,
    /// Readings at or above the threshold so far.
    good: u32,
    last_percent: Option<f64>,
}

/// Decides whether full-screen windows of unknown executables are games,
/// from the 3D use of their process. The counters are only read for a
/// candidate that has no verdict yet.
#[derive(Debug, Default)]
struct GpuJudge {
    /// Processes judged to be games, with the last 3D use measured. Kept
    /// while the process lives.
    games: HashMap<u32, f64>,
    /// Processes judged not to be games: until when, and the 3D use
    /// measured (`None`: the counters could not be read).
    not_games: HashMap<u32, (Instant, Option<f64>)>,
    pending: Option<Pending>,
}

impl GpuJudge {
    /// One poll with the candidate `pid` in the foreground. Returns the
    /// verdict (`None`: still measuring) and the last 3D use measured.
    ///
    /// `read` reads the counters (3D use per process since the previous
    /// reading; `None` if they are unavailable). A new candidate takes
    /// three polls: one reading to set the starting point, then
    /// [`GPU_READINGS`] that count.
    fn judge(
        &mut self,
        pid: u32,
        now: Instant,
        read: &mut dyn FnMut() -> Option<HashMap<u32, f64>>,
    ) -> (Option<bool>, Option<f64>) {
        if let Some(&percent) = self.games.get(&pid) {
            self.pending = None;
            return (Some(true), Some(percent));
        }
        if let Some(&(until, percent)) = self.not_games.get(&pid) {
            if now < until {
                self.pending = None;
                return (Some(false), percent);
            }
            self.not_games.remove(&pid);
        }

        let Some(pending) = self.pending.as_mut().filter(|p| p.pid == pid) else {
            // A new candidate: this reading only sets the starting point of
            // the next one (what it measures began at the previous reading,
            // whenever that was).
            if read().is_none() {
                self.not_games.insert(pid, (now + NOT_GAME_TTL, None));
                return (Some(false), None);
            }
            self.pending = Some(Pending {
                pid,
                last_reading: now,
                good: 0,
                last_percent: None,
            });
            return (None, None);
        };
        if now.duration_since(pending.last_reading) < MIN_READING_INTERVAL {
            return (None, pending.last_percent);
        }
        let Some(usage) = read() else {
            self.pending = None;
            self.not_games.insert(pid, (now + NOT_GAME_TTL, None));
            return (Some(false), None);
        };
        let percent = usage.get(&pid).copied().unwrap_or(0.0);
        pending.last_reading = now;
        pending.last_percent = Some(percent);
        if percent < GPU_GAME_THRESHOLD {
            self.pending = None;
            self.not_games
                .insert(pid, (now + NOT_GAME_TTL, Some(percent)));
            return (Some(false), Some(percent));
        }
        pending.good += 1;
        if pending.good < GPU_READINGS {
            return (None, Some(percent));
        }
        self.pending = None;
        self.games.insert(pid, percent);
        (Some(true), Some(percent))
    }

    /// The foreground window is not a candidate: a measure in progress is
    /// dropped (its readings would no longer follow each other).
    fn no_candidate(&mut self) {
        self.pending = None;
    }

    /// Forgets the processes that `alive` does not know any more.
    fn retain(&mut self, alive: impl Fn(u32) -> bool) {
        self.games.retain(|pid, _| alive(*pid));
        self.not_games.retain(|pid, _| alive(*pid));
    }
}

/// What the last poll saw in the foreground, for diagnostics (`detect`).
#[derive(Debug, Clone, PartialEq)]
pub struct ProbeReport {
    pub facts: WindowFacts,
    pub verdict: Verdict,
    /// 3D use of the window's process, in percent. Only measured for a
    /// [`Verdict::NeedsGpuCheck`] window; `None` before the first reading.
    pub gpu_3d_percent: Option<f64>,
    /// Whether the window is a game's. `None`: still measuring.
    pub is_game: Option<bool>,
}

/// Detects the running game. Call [`Detector::poll`] once per second.
pub struct Detector {
    lists: GameLists,
    tracker: GameTracker,
    judge: GpuJudge,
    /// Where the processes seen in front come from, asked once each.
    origins: HashMap<u32, Origin>,
    /// Opened for the first candidate that needs it.
    gpu: Option<GpuUsage>,
    gpu_failure_logged: bool,
    last_probe: Option<ProbeReport>,
}

impl Detector {
    pub fn new(lists: GameLists) -> Self {
        Detector {
            lists,
            tracker: GameTracker::new(),
            judge: GpuJudge::default(),
            origins: HashMap::new(),
            gpu: None,
            gpu_failure_logged: false,
            last_probe: None,
        }
    }

    /// Replaces the lists (profiles or exclusions changed). The current
    /// game is kept, unless it is now excluded: it stops at the next poll.
    pub fn set_lists(&mut self, lists: GameLists) {
        self.lists = lists;
    }

    /// The game being followed.
    pub fn current(&self) -> Option<&DetectedGame> {
        self.tracker.current()
    }

    /// The foreground window seen by the last [`Detector::poll`], with its
    /// verdict. `None` before the first poll, or if there was no window.
    pub fn last_probe(&self) -> Option<ProbeReport> {
        self.last_probe.clone()
    }

    /// Looks at the foreground window and the running processes, and
    /// returns what changed.
    pub fn poll(&mut self, now: Instant) -> Vec<GameEvent> {
        let processes = snapshot();
        if processes.is_empty() {
            // The snapshot failed: nothing can be said, above all not that
            // the game ended.
            return Vec::new();
        }
        self.judge
            .retain(|pid| processes.iter().any(|p| p.pid == pid));
        self.origins
            .retain(|pid, _| processes.iter().any(|p| p.pid == *pid));

        self.last_probe = probe::foreground_facts_in(&processes).map(|facts| {
            let verdict = classify(&facts, &self.lists, || {
                *self.origins.entry(facts.pid).or_insert_with(|| {
                    process_path(facts.pid).map_or(Origin::Unknown, |path| stores::origin(&path))
                })
            });
            let (is_game, gpu_3d_percent) = match verdict {
                Verdict::Game => (Some(true), None),
                Verdict::NotGame => (Some(false), None),
                Verdict::NeedsGpuCheck => {
                    let (gpu, logged) = (&mut self.gpu, &mut self.gpu_failure_logged);
                    self.judge
                        .judge(facts.pid, now, &mut || read_gpu(gpu, logged))
                }
            };
            ProbeReport {
                facts,
                verdict,
                gpu_3d_percent,
                is_game,
            }
        });
        if !matches!(&self.last_probe, Some(p) if p.verdict == Verdict::NeedsGpuCheck) {
            self.judge.no_candidate();
        }

        let foreground = self
            .last_probe
            .as_ref()
            .map(|p| (p.facts.clone(), p.is_game == Some(true)));
        // A process id is reused once its process has ended: the game is
        // alive only if the id still names its executable.
        let current = self.tracker.current().cloned();
        let alive = |pid: u32| {
            processes.iter().any(|p| {
                p.pid == pid
                    && current
                        .as_ref()
                        .is_none_or(|game| game.pid != pid || game.exe.eq_ignore_ascii_case(&p.exe))
            })
        };
        let window_of = |pid: u32| match &current {
            Some(game) if game.pid == pid => probe::window_to_follow(pid, game.hwnd),
            _ => probe::main_window_of(pid),
        };
        self.tracker
            .tick(now, foreground, &alive, &window_of, &self.lists)
    }
}

/// Reads the 3D use of every process, opening the counters first if
/// needed. `None` if they cannot be opened (logged once).
fn read_gpu(gpu: &mut Option<GpuUsage>, failure_logged: &mut bool) -> Option<HashMap<u32, f64>> {
    if gpu.is_none() {
        match GpuUsage::new() {
            Ok(usage) => *gpu = Some(usage),
            Err(e) => {
                if !*failure_logged {
                    tracing::warn!(
                        "cannot read GPU activity: full-screen games without a profile \
                         are not detected ({e})"
                    );
                    *failure_logged = true;
                }
                return None;
            }
        }
    }
    gpu.as_mut().map(GpuUsage::sample)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    fn window(pid: u32, hwnd: isize, exe: &str) -> WindowFacts {
        WindowFacts {
            hwnd,
            pid,
            exe: exe.into(),
            covers_monitor: true,
            cloaked: false,
            minimized: false,
            own_process: false,
            overlay: false,
        }
    }

    fn game(pid: u32, hwnd: isize, exe: &str, name: &str) -> DetectedGame {
        DetectedGame {
            pid,
            exe: exe.into(),
            name: name.into(),
            hwnd,
        }
    }

    /// A tracker whose polls see every process alive and the windows of
    /// `windows` (pid, hwnd), unless said otherwise.
    struct Scene {
        tracker: GameTracker,
        lists: GameLists,
        /// The time of the next poll.
        now: Instant,
    }

    impl Scene {
        fn new() -> Self {
            Scene {
                tracker: GameTracker::new(),
                lists: GameLists::new(&[], &[]),
                now: Instant::now(),
            }
        }

        fn tick(
            &mut self,
            foreground: Option<(WindowFacts, bool)>,
            dead: &[u32],
            windows: &[(u32, isize)],
        ) -> Vec<GameEvent> {
            let now = self.now;
            self.now += Duration::from_secs(1);
            self.tracker.tick(
                now,
                foreground,
                &|pid| !dead.contains(&pid),
                &|pid| windows.iter().find(|(p, _)| *p == pid).map(|(_, w)| *w),
                &self.lists,
            )
        }

        /// Starts `StarCitizen.exe` (pid 100, window 0xA).
        fn with_game() -> Self {
            let mut scene = Scene::new();
            let front = Some((window(100, 0xA, "StarCitizen.exe"), true));
            let events = scene.tick(front, &[], &[(100, 0xA)]);
            assert_eq!(
                events,
                [GameEvent::Started(game(
                    100,
                    0xA,
                    "StarCitizen.exe",
                    "Star Citizen"
                ))]
            );
            scene
        }
    }

    #[test]
    fn a_game_window_in_the_foreground_starts_the_game() {
        let mut scene = Scene::new();
        // Nothing, then a window that is not a game.
        assert_eq!(scene.tick(None, &[], &[]), []);
        let desktop = Some((window(7, 0x1, "explorer.exe"), false));
        assert_eq!(scene.tick(desktop, &[], &[]), []);
        assert_eq!(scene.tracker.current(), None);

        let scene = Scene::with_game();
        assert_eq!(
            scene.tracker.current(),
            Some(&game(100, 0xA, "StarCitizen.exe", "Star Citizen"))
        );
    }

    #[test]
    fn the_game_is_kept_in_the_background_and_minimized() {
        let mut scene = Scene::with_game();
        // Still in the foreground: nothing new.
        let front = Some((window(100, 0xA, "StarCitizen.exe"), true));
        assert_eq!(scene.tick(front, &[], &[(100, 0xA)]), []);
        // Alt-tab to the desktop.
        let desktop = Some((window(7, 0x1, "explorer.exe"), false));
        assert_eq!(scene.tick(desktop, &[], &[(100, 0xA)]), []);
        // Minimized: its own window is in front, but is not a game window.
        let minimized = WindowFacts {
            minimized: true,
            covers_monitor: false,
            ..window(100, 0xA, "StarCitizen.exe")
        };
        assert_eq!(scene.tick(Some((minimized, false)), &[], &[(100, 0xA)]), []);
        // No foreground window at all (focus changing).
        assert_eq!(scene.tick(None, &[], &[(100, 0xA)]), []);
        assert_eq!(scene.tracker.current().map(|g| g.pid), Some(100));
    }

    #[test]
    fn the_game_stops_when_its_process_ends() {
        let mut scene = Scene::with_game();
        let desktop = Some((window(7, 0x1, "explorer.exe"), false));
        assert_eq!(
            scene.tick(desktop, &[100], &[]),
            [GameEvent::Stopped(game(
                100,
                0xA,
                "StarCitizen.exe",
                "Star Citizen"
            ))]
        );
        assert_eq!(scene.tracker.current(), None);
        assert_eq!(scene.tick(None, &[100], &[]), []);
    }

    #[test]
    fn the_game_stops_when_the_user_excludes_it() {
        let mut scene = Scene::with_game();
        scene.lists = GameLists::new(&[], &["starcitizen.exe".to_string()]);
        // In front, but no longer a game.
        let front = Some((window(100, 0xA, "StarCitizen.exe"), false));
        assert_eq!(
            scene.tick(front.clone(), &[], &[(100, 0xA)]),
            [GameEvent::Stopped(game(
                100,
                0xA,
                "StarCitizen.exe",
                "Star Citizen"
            ))]
        );
        assert_eq!(scene.tick(front, &[], &[(100, 0xA)]), []);
    }

    #[test]
    fn a_recreated_window_is_reported_once() {
        let mut scene = Scene::with_game();
        // Window destroyed, process alive, no new window yet (a crash also
        // looks like this): the game is kept, with its old window.
        assert_eq!(scene.tick(None, &[], &[]), []);
        assert_eq!(scene.tracker.current().map(|g| g.hwnd), Some(0xA));
        // The new window.
        let changed = game(100, 0xB, "StarCitizen.exe", "Star Citizen");
        assert_eq!(
            scene.tick(None, &[], &[(100, 0xB)]),
            [GameEvent::WindowChanged(changed.clone())]
        );
        assert_eq!(scene.tracker.current(), Some(&changed));
        let front = Some((window(100, 0xB, "StarCitizen.exe"), true));
        assert_eq!(scene.tick(front, &[], &[(100, 0xB)]), []);
    }

    #[test]
    fn a_crash_stops_the_game_only_when_the_process_ends() {
        let mut scene = Scene::with_game();
        // The window closes first; the crash reporter is in front.
        let reporter = Some((window(300, 0x30, "WerFault.exe"), false));
        assert_eq!(scene.tick(reporter.clone(), &[], &[]), []);
        assert_eq!(scene.tick(reporter.clone(), &[], &[]), []);
        // Then the process ends.
        assert_eq!(
            scene.tick(reporter, &[100], &[]),
            [GameEvent::Stopped(game(
                100,
                0xA,
                "StarCitizen.exe",
                "Star Citizen"
            ))]
        );
    }

    #[test]
    fn another_game_in_the_foreground_replaces_the_first() {
        let mut scene = Scene::with_game();
        let second = Some((window(200, 0xC, "helldivers2.exe"), true));
        // Not before it has stayed there.
        for _ in 0..10 {
            assert_eq!(
                scene.tick(second.clone(), &[], &[(100, 0xA), (200, 0xC)]),
                []
            );
        }
        assert_eq!(
            scene.tick(second, &[], &[(100, 0xA), (200, 0xC)]),
            [
                GameEvent::Stopped(game(100, 0xA, "StarCitizen.exe", "Star Citizen")),
                GameEvent::Started(game(200, 0xC, "helldivers2.exe", "Helldivers 2")),
            ]
        );
        assert_eq!(scene.tracker.current().map(|g| g.pid), Some(200));
    }

    #[test]
    fn an_overlay_looked_at_for_a_moment_does_not_replace_the_game() {
        let mut scene = Scene::with_game();
        let windows = [(100, 0xA), (200, 0xC)];
        let overlay = Some((window(200, 0xC, "Overlay.exe"), true));
        let front = Some((window(100, 0xA, "StarCitizen.exe"), true));
        // Time and again: each time counts from its own start.
        for _ in 0..5 {
            for _ in 0..9 {
                assert_eq!(scene.tick(overlay.clone(), &[], &windows), []);
            }
            assert_eq!(scene.tick(front.clone(), &[], &windows), []);
        }
        assert_eq!(scene.tracker.current().map(|g| g.pid), Some(100));
    }

    #[test]
    fn a_game_that_starts_as_the_previous_one_ends_is_seen_in_the_same_poll() {
        let mut scene = Scene::with_game();
        let second = Some((window(200, 0xC, "unknown.exe"), true));
        assert_eq!(
            scene.tick(second, &[100], &[(200, 0xC)]),
            [
                GameEvent::Stopped(game(100, 0xA, "StarCitizen.exe", "Star Citizen")),
                GameEvent::Started(game(200, 0xC, "unknown.exe", "unknown")),
            ]
        );
    }

    /// Runs `judge` with a reading of `percent` for process 50, and counts
    /// the readings in `readings`.
    fn judge_with(
        judge: &mut GpuJudge,
        now: Instant,
        percent: f64,
        readings: &Cell<u32>,
    ) -> (Option<bool>, Option<f64>) {
        judge.judge(50, now, &mut || {
            readings.set(readings.get() + 1);
            Some(HashMap::from([(50, percent), (51, 80.0)]))
        })
    }

    const SECOND: Duration = Duration::from_secs(1);

    #[test]
    fn two_readings_with_3d_use_make_a_game() {
        let (mut judge, readings, t) = (GpuJudge::default(), Cell::new(0), Instant::now());
        // The first reading only sets the starting point.
        assert_eq!(judge_with(&mut judge, t, 99.0, &readings), (None, None));
        assert_eq!(
            judge_with(&mut judge, t + SECOND, 35.0, &readings),
            (None, Some(35.0))
        );
        assert_eq!(
            judge_with(&mut judge, t + 2 * SECOND, 1.0, &readings),
            (Some(true), Some(1.0))
        );
        assert_eq!(readings.get(), 3);
        // Judged: the counters are not read any more.
        assert_eq!(
            judge_with(&mut judge, t + 3 * SECOND, 0.0, &readings),
            (Some(true), Some(1.0))
        );
        assert_eq!(
            judge_with(&mut judge, t + 600 * SECOND, 0.0, &readings),
            (Some(true), Some(1.0))
        );
        assert_eq!(readings.get(), 3);
    }

    #[test]
    fn a_reading_without_3d_use_is_not_a_game_for_30_seconds() {
        let (mut judge, readings, t) = (GpuJudge::default(), Cell::new(0), Instant::now());
        assert_eq!(judge_with(&mut judge, t, 0.0, &readings), (None, None));
        assert_eq!(
            judge_with(&mut judge, t + SECOND, 40.0, &readings),
            (None, Some(40.0))
        );
        // A video paused, a still image: below 1 %.
        assert_eq!(
            judge_with(&mut judge, t + 2 * SECOND, 0.9, &readings),
            (Some(false), Some(0.9))
        );
        assert_eq!(readings.get(), 3);
        // Kept, without reading, until 30 s after the verdict.
        assert_eq!(
            judge_with(&mut judge, t + 31 * SECOND, 50.0, &readings),
            (Some(false), Some(0.9))
        );
        assert_eq!(readings.get(), 3);
        // Then measured again from the start.
        assert_eq!(
            judge_with(&mut judge, t + 32 * SECOND, 50.0, &readings),
            (None, None)
        );
        assert_eq!(
            judge_with(&mut judge, t + 33 * SECOND, 50.0, &readings),
            (None, Some(50.0))
        );
        assert_eq!(
            judge_with(&mut judge, t + 34 * SECOND, 50.0, &readings),
            (Some(true), Some(50.0))
        );
    }

    #[test]
    fn a_process_missing_from_the_reading_uses_no_3d() {
        let (mut judge, t) = (GpuJudge::default(), Instant::now());
        let mut read = || Some(HashMap::from([(51, 80.0)]));
        assert_eq!(judge.judge(50, t, &mut read), (None, None));
        assert_eq!(
            judge.judge(50, t + SECOND, &mut read),
            (Some(false), Some(0.0))
        );
    }

    #[test]
    fn readings_are_at_least_a_second_apart() {
        let (mut judge, readings, t) = (GpuJudge::default(), Cell::new(0), Instant::now());
        let ms = Duration::from_millis;
        assert_eq!(judge_with(&mut judge, t, 50.0, &readings), (None, None));
        // Polled again too soon: no reading.
        assert_eq!(
            judge_with(&mut judge, t + ms(200), 50.0, &readings),
            (None, None)
        );
        assert_eq!(readings.get(), 1);
        assert_eq!(
            judge_with(&mut judge, t + ms(1000), 50.0, &readings),
            (None, Some(50.0))
        );
        assert_eq!(
            judge_with(&mut judge, t + ms(1500), 50.0, &readings),
            (None, Some(50.0))
        );
        assert_eq!(readings.get(), 2);
        assert_eq!(
            judge_with(&mut judge, t + ms(2000), 50.0, &readings),
            (Some(true), Some(50.0))
        );
    }

    #[test]
    fn a_candidate_that_left_the_foreground_is_measured_from_the_start() {
        let (mut judge, readings, t) = (GpuJudge::default(), Cell::new(0), Instant::now());
        assert_eq!(judge_with(&mut judge, t, 50.0, &readings), (None, None));
        assert_eq!(
            judge_with(&mut judge, t + SECOND, 50.0, &readings),
            (None, Some(50.0))
        );
        judge.no_candidate();
        // Back a minute later: the reading covers that minute, not the
        // last second, and only sets the starting point.
        assert_eq!(
            judge_with(&mut judge, t + 60 * SECOND, 50.0, &readings),
            (None, None)
        );
        // Another candidate takes the foreground: same.
        let mut read = || Some(HashMap::from([(51, 80.0)]));
        assert_eq!(judge.judge(51, t + 61 * SECOND, &mut read), (None, None));
        assert_eq!(
            judge.judge(51, t + 62 * SECOND, &mut read),
            (None, Some(80.0))
        );
    }

    #[test]
    fn without_counters_a_candidate_is_not_a_game() {
        let (mut judge, t) = (GpuJudge::default(), Instant::now());
        let readings = Cell::new(0);
        let mut read = || {
            readings.set(readings.get() + 1);
            None
        };
        assert_eq!(judge.judge(50, t, &mut read), (Some(false), None));
        assert_eq!(judge.judge(50, t + SECOND, &mut read), (Some(false), None));
        // Tried again after 30 s.
        assert_eq!(
            judge.judge(50, t + 31 * SECOND, &mut read),
            (Some(false), None)
        );
        assert_eq!(readings.get(), 2);
    }

    #[test]
    fn verdicts_of_ended_processes_are_forgotten() {
        let (mut judge, readings, t) = (GpuJudge::default(), Cell::new(0), Instant::now());
        for i in 0..3 {
            judge_with(&mut judge, t + i * SECOND, 50.0, &readings);
        }
        assert_eq!(
            judge_with(&mut judge, t + 3 * SECOND, 50.0, &readings).0,
            Some(true)
        );
        // The process ended; its id now names another process.
        judge.retain(|pid| pid != 50);
        assert_eq!(
            judge_with(&mut judge, t + 4 * SECOND, 50.0, &readings),
            (None, None)
        );
    }
}
