//! What the foreground window is, from facts read without touching its
//! process.

use windows::Win32::Foundation::RECT;

use super::lists::GameLists;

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
}

/// What the lists and the shape of a window say of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Game,
    NotGame,
    /// Covers its monitor, unknown executable: a game if it uses the GPU's
    /// 3D engine.
    NeedsGpuCheck,
}

/// Classifies a window. Our own windows, cloaked and minimized ones, and
/// excluded executables are never games; a known executable (built-in or
/// with a profile) is a game even windowed; any other window is a
/// candidate only if its client area covers its monitor.
pub fn classify(facts: &WindowFacts, lists: &GameLists) -> Verdict {
    if facts.own_process || facts.cloaked || facts.minimized || lists.is_excluded(&facts.exe) {
        Verdict::NotGame
    } else if lists.is_known(&facts.exe) {
        Verdict::Game
    } else if facts.covers_monitor {
        Verdict::NeedsGpuCheck
    } else {
        Verdict::NotGame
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
