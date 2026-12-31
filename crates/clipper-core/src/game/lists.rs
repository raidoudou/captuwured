//! Which executables are games, and which never are: the built-in lists,
//! the user's exclusions and the game profiles.

use std::collections::{HashMap, HashSet};

use crate::config::profile::GameProfile;

/// Executables never taken for a game, even full screen with 3D activity:
/// the shell, browsers, chat and video players, launchers, remote desktop,
/// tools.
const BUILTIN_EXCLUSIONS: &[&str] = &[
    "explorer.exe",
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "opera.exe",
    "brave.exe",
    "vivaldi.exe",
    "Discord.exe",
    "DiscordPTB.exe",
    "DiscordCanary.exe",
    "vlc.exe",
    "mpc-hc64.exe",
    "mpc-hc.exe",
    "mpc-be64.exe",
    "mpv.exe",
    "PotPlayerMini64.exe",
    "Microsoft.Media.Player.exe",
    "Video.UI.exe",
    "wmplayer.exe",
    "Netflix.exe",
    "obs64.exe",
    "steamwebhelper.exe",
    "Spotify.exe",
    "Teams.exe",
    "ms-teams.exe",
    "ApplicationFrameHost.exe",
    "LockApp.exe",
    "SearchHost.exe",
    "StartMenuExperienceHost.exe",
    "ShellExperienceHost.exe",
    "TextInputHost.exe",
    "RadeonSoftware.exe",
    "Code.exe",
    "devenv.exe",
    "WindowsTerminal.exe",
    "mstsc.exe",
    "ShareX.exe",
    "SnippingTool.exe",
    "GameBar.exe",
    "NVIDIA App.exe",
    "NVIDIA Overlay.exe",
    "Overwolf.exe",
    "OverwolfBrowser.exe",
    "LosslessScaling.exe",
    "steam.exe",
    "EpicGamesLauncher.exe",
    "Playnite.DesktopApp.exe",
    "Playnite.FullscreenApp.exe",
    "JellyfinMediaPlayer.exe",
    "Plex.exe",
    "Plex HTPC.exe",
    "kodi.exe",
    "Stremio.exe",
    "krita.exe",
    "blender.exe",
    "Photoshop.exe",
    "AfterFX.exe",
    "Adobe Premiere Pro.exe",
    "Resolve.exe",
    "POWERPNT.EXE",
    "Zoom.exe",
    "slack.exe",
    "RSI Launcher.exe",
];

/// Games recognised without a profile, even windowed: executable and name.
const BUILTIN_GAMES: &[(&str, &str)] = &[
    ("StarCitizen.exe", "Star Citizen"),
    ("helldivers2.exe", "Helldivers 2"),
    ("PioneerGame.exe", "ARC Raiders"),
];

/// The built-in games: (executable, name).
pub fn builtin_games() -> &'static [(&'static str, &'static str)] {
    BUILTIN_GAMES
}

/// The built-in exclusions (executables).
pub fn builtin_exclusions() -> &'static [&'static str] {
    BUILTIN_EXCLUSIONS
}

/// The lists a foreground window is checked against. An executable in
/// several lists follows the first of: the user's exclusions, the game
/// profiles, the built-in exclusions, the built-in games. Names are
/// compared without case.
#[derive(Debug, Clone, Default)]
pub struct GameLists {
    /// Lowercase executable names.
    user_excluded: HashSet<String>,
    /// Lowercase executable name → name given by the profile, if any.
    profiles: HashMap<String, Option<String>>,
}

impl GameLists {
    /// `user_excluded`: `[detection] exclude` of `config.toml`.
    pub fn new(profiles: &[GameProfile], user_excluded: &[String]) -> Self {
        GameLists {
            user_excluded: user_excluded.iter().map(|e| key(e)).collect(),
            profiles: profiles
                .iter()
                .map(|p| (key(&p.exe), p.name.clone()))
                .collect(),
        }
    }

    /// Whether `exe` is never a game.
    pub fn is_excluded(&self, exe: &str) -> bool {
        let exe = key(exe);
        if self.user_excluded.contains(&exe) {
            return true;
        }
        !self.profiles.contains_key(&exe) && builtin_exclusion(&exe)
    }

    /// Whether `exe` is a game whatever its window looks like.
    pub fn is_known(&self, exe: &str) -> bool {
        let exe = key(exe);
        if self.user_excluded.contains(&exe) {
            return false;
        }
        self.profiles.contains_key(&exe)
            || (!builtin_exclusion(&exe) && builtin_name(&exe).is_some())
    }

    /// The name of the game `exe`, also its folder in the library: the
    /// profile's name, else the built-in one, else the file name without
    /// `.exe`.
    pub fn display_name(&self, exe: &str) -> String {
        let lower = key(exe);
        if let Some(Some(name)) = self.profiles.get(&lower) {
            return name.clone();
        }
        if let Some(name) = builtin_name(&lower) {
            return name.to_string();
        }
        let exe = exe.trim();
        let stem = exe.len().saturating_sub(".exe".len());
        match exe.get(stem..) {
            Some(extension) if stem > 0 && extension.eq_ignore_ascii_case(".exe") => {
                exe[..stem].to_string()
            }
            _ => exe.to_string(),
        }
    }
}

/// The name to give the profile created for `exe` when it is detected: the
/// one of its store (`store`), else the product name of its executable
/// (`product`), else the title of its window, cleaned ([`clean_game_name`]). `None` for a built-in game (its
/// name is known) or when neither says more than an engine's name: the
/// game is then named after its file.
pub fn detected_name(
    exe: &str,
    store: Option<&str>,
    product: Option<&str>,
    title: &str,
) -> Option<String> {
    if builtin_name(&key(exe)).is_some() {
        return None;
    }
    store
        .and_then(clean_game_name)
        .or_else(|| product.and_then(clean_game_name))
        .or_else(|| clean_game_name(title))
}

/// `raw` without the ™, ® and © marks and their spaces doubled, trimmed;
/// `None` when nothing is left, when it is too long for a name, or when it
/// is the name of an engine or of Windows, not of a game.
pub fn clean_game_name(raw: &str) -> Option<String> {
    const GENERIC: [&str; 14] = [
        "unrealengine",
        "unity",
        "unityplayer",
        "bootstrappackagedgame",
        "unrealgame",
        "godotengine",
        "gamemaker",
        "gamemakerstudio",
        "electron",
        "nwjs",
        "javaplatformse8",
        "openjdkplatformbinary",
        "microsoftwindowsoperatingsystem",
        "game",
    ];
    let marks: String = raw
        .chars()
        .map(|c| {
            if matches!(c, '™' | '®' | '©') {
                ' '
            } else {
                c
            }
        })
        .collect();
    let name = marks.split_whitespace().collect::<Vec<_>>().join(" ");
    let name = name.trim_matches(|c: char| c == '-' || c == ':' || c.is_whitespace());
    let squashed: String = name
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    if squashed.is_empty() || name.chars().count() > 80 || GENERIC.contains(&squashed.as_str()) {
        return None;
    }
    Some(name.to_string())
}

/// The form executables are compared in.
fn key(exe: &str) -> String {
    exe.trim().to_lowercase()
}

/// Whether `exe` (as [`key`] gives it) is a built-in exclusion.
fn builtin_exclusion(exe: &str) -> bool {
    BUILTIN_EXCLUSIONS.iter().any(|e| key(e) == exe)
}

/// The built-in name of the game `exe` (as [`key`] gives it).
fn builtin_name(exe: &str) -> Option<&'static str> {
    BUILTIN_GAMES
        .iter()
        .find(|(e, _)| key(e) == exe)
        .map(|(_, name)| *name)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::config::profile::ProfileOverrides;

    fn profile(exe: &str, name: Option<&str>) -> GameProfile {
        GameProfile {
            exe: exe.into(),
            name: name.map(str::to_string),
            overrides: ProfileOverrides::default(),
            file: PathBuf::from("unused.toml"),
        }
    }

    #[test]
    fn built_in_lists_apply_without_case() {
        let lists = GameLists::new(&[], &[]);
        assert!(lists.is_excluded("chrome.exe"));
        assert!(lists.is_excluded("DISCORD.EXE"));
        assert!(!lists.is_known("chrome.exe"));
        assert!(lists.is_known("starcitizen.exe"));
        assert!(lists.is_known("PioneerGame.exe"));
        assert_eq!(lists.display_name("pioneergame.exe"), "ARC Raiders");
        assert!(!lists.is_excluded("StarCitizen.exe"));
        assert!(!lists.is_excluded("unknown.exe"));
        assert!(!lists.is_known("unknown.exe"));
    }

    #[test]
    fn full_screen_video_players_are_excluded() {
        let lists = GameLists::new(&[], &[]);
        for exe in [
            "vlc.exe",
            "mpc-hc64.exe",
            "mpc-hc.exe",
            "mpc-be64.exe",
            "mpv.exe",
            "PotPlayerMini64.exe",
            "Microsoft.Media.Player.exe",
            "Video.UI.exe",
            "wmplayer.exe",
            "Netflix.exe",
        ] {
            assert!(lists.is_excluded(exe), "{exe}");
        }
    }

    #[test]
    fn launchers_remote_desktop_and_terminals_are_excluded() {
        let lists = GameLists::new(&[], &[]);
        assert!(lists.is_excluded("rsi launcher.exe"));
        assert!(lists.is_excluded("MSTSC.EXE"));
        assert!(lists.is_excluded("windowsterminal.exe"));
    }

    #[test]
    fn a_profile_wins_over_a_built_in_exclusion() {
        let lists = GameLists::new(&[profile("VLC.exe", None)], &[]);
        assert!(!lists.is_excluded("vlc.exe"));
        assert!(lists.is_known("vlc.exe"));
    }

    #[test]
    fn a_user_exclusion_wins_over_everything() {
        let excluded = ["Game.exe".to_string(), "starcitizen.exe".to_string()];
        let lists = GameLists::new(&[profile("game.exe", Some("Game"))], &excluded);
        assert!(lists.is_excluded("game.exe"));
        assert!(!lists.is_known("game.exe"));
        assert!(lists.is_excluded("StarCitizen.exe"));
        assert!(!lists.is_known("StarCitizen.exe"));
    }

    #[test]
    fn an_excluded_exe_with_a_profile_is_not_a_game() {
        // A false game (ShareX, 2026-12-14) got its profile at detection;
        // excluding it is enough.
        let lists = GameLists::new(&[profile("ShareX.exe", None)], &["sharex.exe".into()]);
        assert!(!lists.is_known("ShareX.exe"));
        assert!(lists.is_excluded("ShareX.exe"));
    }

    #[test]
    fn a_game_name_is_cleaned() {
        assert_eq!(
            clean_game_name("STAR WARS™ Battlefront™").as_deref(),
            Some("STAR WARS Battlefront")
        );
        assert_eq!(
            clean_game_name("  Risk  of Rain 2 ®  - ").as_deref(),
            Some("Risk of Rain 2")
        );
        for generic in [
            "Unreal Engine",
            "UnityPlayer",
            "BootstrapPackagedGame",
            "",
            " ™ ",
            "---",
        ] {
            assert_eq!(clean_game_name(generic), None, "{generic}");
        }
        assert_eq!(
            clean_game_name("Microsoft® Windows® Operating System"),
            None
        );
        assert_eq!(clean_game_name(&"x".repeat(81)), None);
    }

    #[test]
    fn a_detected_game_takes_its_product_then_its_title() {
        assert_eq!(
            detected_name(
                "starwarsbattlefront.exe",
                None,
                Some("STAR WARS™ Battlefront™"),
                "SWBF"
            )
            .as_deref(),
            Some("STAR WARS Battlefront")
        );
        assert_eq!(
            detected_name(
                "game.exe",
                None,
                Some("Unreal Engine"),
                "Deep Rock Galactic"
            )
            .as_deref(),
            Some("Deep Rock Galactic")
        );
        // Dome Keeper says it is « Godot Engine »; Steam knows better.
        assert_eq!(
            detected_name(
                "domekeeper.exe",
                Some("Dome Keeper"),
                Some("Godot Engine"),
                "x"
            )
            .as_deref(),
            Some("Dome Keeper")
        );
        assert_eq!(detected_name("game.exe", None, None, "").as_deref(), None);
        // A built-in game keeps its known name.
        assert_eq!(
            detected_name(
                "PioneerGame.exe",
                Some("ARC Raiders"),
                Some("PioneerGame"),
                "ARC"
            ),
            None
        );
    }

    #[test]
    fn display_name_is_the_profile_then_the_built_in_then_the_file_name() {
        let profiles = [
            profile("starcitizen.exe", Some("SC")),
            profile("helldivers2.exe", None),
            profile("other.exe", None),
        ];
        let lists = GameLists::new(&profiles, &[]);
        assert_eq!(lists.display_name("StarCitizen.exe"), "SC");
        // A profile without a name leaves the built-in name.
        assert_eq!(lists.display_name("HELLDIVERS2.EXE"), "Helldivers 2");
        assert_eq!(lists.display_name("other.exe"), "other");
        assert_eq!(
            GameLists::new(&[], &[]).display_name("Some Game.EXE"),
            "Some Game"
        );
        assert_eq!(
            GameLists::new(&[], &[]).display_name("noextension"),
            "noextension"
        );
    }

    #[test]
    fn the_built_in_lists_are_exposed() {
        assert!(builtin_exclusions().contains(&"explorer.exe"));
        assert!(builtin_games().contains(&("StarCitizen.exe", "Star Citizen")));
        // A built-in game must not be excluded by the built-in list.
        for (exe, _) in builtin_games() {
            assert!(
                !builtin_exclusions()
                    .iter()
                    .any(|e| e.eq_ignore_ascii_case(exe)),
                "{exe}"
            );
        }
    }
}
