//! What the foreground window is, from facts read without touching its
//! process.

use windows::Win32::Foundation::RECT;

use super::lists::GameLists;
use super::stores::Origin;

/// What is known of a window. Nothing here needs a handle on the process
/// that owns it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowFacts {
    pub hwnd: isize,
    pub pid: u32,
    /// Executable file name of the owner, without its path.
    pub exe: String,
    /// The client area covers the whole monitor the window is on.
    pub covers_monitor: bool,
    /// Hidden by the system (`DWMWA_CLOAKED`): another virtual desktop, a
    /// suspended app.
    pub cloaked: bool,
    pub minimized: bool,
    /// The window is one of ours.
    pub own_process: bool,
    /// Drawn over other windows, or left out of the taskbar: an overlay, a
    /// screen-capture tool. No game shows itself so.
    pub overlay: bool,
}

/// What the lists and the shape of a window say of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Game,
    NotGame,
    /// Unknown executable that covers its monitor or comes from a game store:
    /// a game if it uses the GPU's 3D engine.
    NeedsGpuCheck,
}

/// Classifies a window. Our own windows, cloaked and minimized ones, and
/// excluded executables are never games; a known executable (built-in or
/// with a profile) is a game even windowed; an overlay is not a game; any
/// other window is a candidate if its client area covers its monitor, or if
/// a store installed it as a game, and never if a store installed it as a
/// tool. `origin` is only asked when it matters.
pub fn classify(
    facts: &WindowFacts,
    lists: &GameLists,
    origin: impl FnOnce() -> Origin,
) -> Verdict {
    if facts.own_process || facts.cloaked || facts.minimized || lists.is_excluded(&facts.exe) {
        Verdict::NotGame
    } else if lists.is_known(&facts.exe) {
        Verdict::Game
    } else if facts.overlay {
        Verdict::NotGame
    } else {
        match origin() {
            Origin::Game => Verdict::NeedsGpuCheck,
            Origin::Unknown if facts.covers_monitor => Verdict::NeedsGpuCheck,
            Origin::Unknown | Origin::Tool => Verdict::NotGame,
        }
    }
}

/// Whether the client rectangle covers the whole monitor (both in screen
/// coordinates, physical pixels).
pub fn covers(client: RECT, monitor: RECT) -> bool {
    client.left <= monitor.left
        && client.top <= monitor.top
        && client.right >= monitor.right
        && client.bottom >= monitor.bottom
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// [`super::classify`] for a program of no store.
    fn classify(facts: &WindowFacts, lists: &GameLists) -> Verdict {
        super::classify(facts, lists, || Origin::Unknown)
    }
    use crate::config::profile::{GameProfile, ProfileOverrides};

    fn facts(exe: &str, covers_monitor: bool) -> WindowFacts {
        WindowFacts {
            hwnd: 0x1234,
            pid: 4321,
            exe: exe.into(),
            covers_monitor,
            cloaked: false,
            minimized: false,
            own_process: false,
            overlay: false,
        }
    }

    fn profile(exe: &str) -> GameProfile {
        GameProfile {
            exe: exe.into(),
            name: None,
            overrides: ProfileOverrides::default(),
            file: PathBuf::from("unused.toml"),
        }
    }

    #[test]
    fn classify_follows_the_lists_then_the_shape() {
        let lists = GameLists::new(&[], &[]);
        // Full-screen browser (a video): never a game.
        assert_eq!(
            classify(&facts("chrome.exe", true), &lists),
            Verdict::NotGame
        );
        // Known game in a window.
        assert_eq!(
            classify(&facts("StarCitizen.exe", false), &lists),
            Verdict::Game
        );
        // Unknown and full screen: ask the GPU.
        assert_eq!(
            classify(&facts("unknown.exe", true), &lists),
            Verdict::NeedsGpuCheck
        );
        // Maximized: the title bar and the taskbar keep the client area
        // from covering the monitor.
        assert_eq!(
            classify(&facts("unknown.exe", false), &lists),
            Verdict::NotGame
        );
    }

    #[test]
    fn a_store_tells_a_windowed_game_from_a_tool() {
        let lists = GameLists::new(&[], &["excluded.exe".to_string()]);
        let from = |exe: &str, covers: bool, origin: Origin| {
            super::classify(&facts(exe, covers), &lists, || origin)
        };
        assert_eq!(
            from("game.exe", false, Origin::Game),
            Verdict::NeedsGpuCheck
        );
        assert_eq!(from("tool.exe", true, Origin::Tool), Verdict::NotGame);
        assert_eq!(from("excluded.exe", true, Origin::Game), Verdict::NotGame);
    }

    #[test]
    fn an_overlay_is_not_a_game_unless_it_has_a_profile() {
        let overlay = WindowFacts {
            overlay: true,
            ..facts("overlay.exe", true)
        };
        let lists = GameLists::new(&[], &[]);
        assert_eq!(classify(&overlay, &lists), Verdict::NotGame);
        // Asked for by the user.
        let lists = GameLists::new(&[profile("overlay.exe")], &[]);
        assert_eq!(classify(&overlay, &lists), Verdict::Game);
    }

    #[test]
    fn hidden_and_own_windows_are_never_games() {
        let lists = GameLists::new(&[], &[]);
        for exe in ["unknown.exe", "StarCitizen.exe"] {
            let cloaked = WindowFacts {
                cloaked: true,
                ..facts(exe, true)
            };
            assert_eq!(classify(&cloaked, &lists), Verdict::NotGame, "{exe}");
            let minimized = WindowFacts {
                minimized: true,
                ..facts(exe, true)
            };
            assert_eq!(classify(&minimized, &lists), Verdict::NotGame, "{exe}");
            let own = WindowFacts {
                own_process: true,
                ..facts(exe, true)
            };
            assert_eq!(classify(&own, &lists), Verdict::NotGame, "{exe}");
        }
    }

    #[test]
    fn the_user_and_the_profiles_override_the_built_in_lists() {
        // Excluded by the user although it has a profile.
        let lists = GameLists::new(&[profile("game.exe")], &["GAME.exe".to_string()]);
        assert_eq!(classify(&facts("game.exe", true), &lists), Verdict::NotGame);
        // A profile on a built-in exclusion makes it a game.
        let lists = GameLists::new(&[profile("vlc.exe")], &[]);
        assert_eq!(classify(&facts("vlc.exe", false), &lists), Verdict::Game);
    }

    #[test]
    fn covers_needs_the_whole_monitor() {
        let rect = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        let monitor = rect(1920, 0, 4480, 1440);
        assert!(covers(monitor, monitor));
        assert!(covers(rect(1919, -1, 4481, 1441), monitor));
        // Shifted by one pixel, in each direction.
        assert!(!covers(rect(1921, 0, 4481, 1440), monitor));
        assert!(!covers(rect(1919, 0, 4479, 1440), monitor));
        assert!(!covers(rect(1920, 1, 4480, 1441), monitor));
        assert!(!covers(rect(1920, -1, 4480, 1439), monitor));
        // An empty client area (minimized window).
        assert!(!covers(rect(0, 0, 0, 0), monitor));
    }
}
