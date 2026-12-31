//! What the game stores know of an executable: Steam (the `appmanifest`
//! files beside its games) and Epic Games (its manifests). A program
//! installed by one of them is a game even in a window, and has its real
//! name there. Files are read, nothing else.

use std::path::{Path, PathBuf};

/// Folders of `steamapps\common` that are not games, lowercase: tools sold
/// on Steam that open full-screen windows or use the GPU.
const STEAM_TOOLS: &[&str] = &[
    "3dmark",
    "aseprite",
    "blender",
    "borderless gaming",
    "crosshair x",
    "displayfusion",
    "fpsvr",
    "godot engine",
    "krita",
    "lossless scaling",
    "obs studio",
    "ovr toolkit",
    "sharex",
    "soundpad",
    "steamvr",
    "steamworks shared",
    "voicemod",
    "vtube studio",
    "wallpaper_engine",
    "xsoverlay",
];

/// Words of the executables that come with a game and are not the game.
const COMPANIONS: &[&str] = &[
    "anticheat",
    "config",
    "crash",
    "editor",
    "install",
    "launcher",
    "redist",
    "server",
    "settings",
    "setup",
    "updater",
];

/// Where an executable comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// No store, or not known: its window alone tells.
    Unknown,
    /// Installed as a game.
    Game,
    /// Installed by a store, but a tool.
    Tool,
}

/// A program installed by a store.
struct Installed {
    /// Its name in the store.
    name: Option<String>,
    tool: bool,
}

/// Where the executable at `path` comes from. A companion of a game (its
/// launcher, its crash reporter) is [`Origin::Unknown`].
pub fn origin(path: &Path) -> Origin {
    origin_in(path, epic_manifests().as_deref())
}

/// The name the store gives to the game whose executable is `path`.
pub fn store_name(path: &Path) -> Option<String> {
    installed(path, epic_manifests().as_deref())?.name
}

fn origin_in(path: &Path, epic: Option<&Path>) -> Origin {
    match installed(path, epic) {
        None => Origin::Unknown,
        Some(found) if found.tool => Origin::Tool,
        Some(_) if is_companion(path) => Origin::Unknown,
        Some(_) => Origin::Game,
    }
}

fn is_companion(path: &Path) -> bool {
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    COMPANIONS.iter().any(|word| stem.contains(word))
}

fn installed(path: &Path, epic: Option<&Path>) -> Option<Installed> {
    steam(path).or_else(|| epic_game(path, epic?))
}

/// The program of `…\steamapps\common\<folder>\…`.
fn steam(path: &Path) -> Option<Installed> {
    let common = path.ancestors().skip(1).find(|dir| {
        named(dir, "common")
            && dir
                .parent()
                .is_some_and(|parent| named(parent, "steamapps"))
    })?;
    let folder = path.strip_prefix(common).ok()?.iter().next()?;
    // A file right in `common` belongs to no game.
    if common.join(folder) == path {
        return None;
    }
    let folder = folder.to_string_lossy().to_lowercase();
    Some(Installed {
        name: steam_name(common.parent()?, &folder),
        tool: STEAM_TOOLS.contains(&folder.as_str()),
    })
}

fn named(dir: &Path, name: &str) -> bool {
    dir.file_name()
        .is_some_and(|last| last.eq_ignore_ascii_case(name))
}

/// The name in the manifest of `steamapps` whose `installdir` is `folder`
/// (lowercase).
fn steam_name(steamapps: &Path, folder: &str) -> Option<String> {
    let manifests = std::fs::read_dir(steamapps).ok()?;
    manifests
        .flatten()
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            name.starts_with("appmanifest_") && name.ends_with(".acf")
        })
        .filter_map(|entry| std::fs::read_to_string(entry.path()).ok())
        .find(|text| acf_value(text, "installdir").is_some_and(|dir| dir.to_lowercase() == folder))
        .and_then(|text| acf_value(&text, "name"))
}

/// The first value of `key` in a file of Steam: lines `"key"  "value"`.
fn acf_value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let rest = line.trim().strip_prefix('"')?;
        let (found, value) = rest.split_once('"')?;
        if !found.eq_ignore_ascii_case(key) {
            return None;
        }
        let value = value.trim().strip_prefix('"')?.strip_suffix('"')?;
        Some(value.replace("\\\"", "\"").replace("\\\\", "\\"))
    })
}

/// The folder of Epic's manifests, one per program installed.
fn epic_manifests() -> Option<PathBuf> {
    let data = std::env::var_os("ProgramData")?;
    Some(PathBuf::from(data).join(r"Epic\EpicGamesLauncher\Data\Manifests"))
}

/// The game of Epic that holds `path`, from the manifests in `dir`. What is
/// not in its category of games (Unreal Engine) is a tool.
fn epic_game(path: &Path, dir: &Path) -> Option<Installed> {
    let wanted = comparable(path);
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|entry| {
            entry
                .path()
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("item"))
        })
        .find_map(|entry| {
            let text = std::fs::read_to_string(entry.path()).ok()?;
            let json: serde_json::Value = serde_json::from_str(&text).ok()?;
            let folder = comparable(Path::new(json["InstallLocation"].as_str()?));
            if folder.as_os_str().is_empty() || !wanted.starts_with(&folder) {
                return None;
            }
            let categories = json["AppCategories"].as_array();
            Some(Installed {
                name: json["DisplayName"].as_str().map(str::to_string),
                tool: categories.is_some_and(|all| !all.iter().any(|category| category == "games")),
            })
        })
}

/// `path` in lowercase, with Windows separators.
fn comparable(path: &Path) -> PathBuf {
    PathBuf::from(path.to_string_lossy().to_lowercase().replace('/', "\\"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `steamapps` folder with the manifest of one game.
    fn steamapps(dir: &Path, folder: &str, name: &str) -> PathBuf {
        let steamapps = dir.join("SteamLibrary").join("steamapps");
        std::fs::create_dir_all(&steamapps).unwrap();
        let text = format!(
            "\"AppState\"\n{{\n\t\"appid\"\t\t\"1\"\n\t\"name\"\t\t\"{name}\"\n\t\
             \"installdir\"\t\t\"{folder}\"\n}}\n"
        );
        std::fs::write(steamapps.join("appmanifest_1.acf"), text).unwrap();
        steamapps
    }

    #[test]
    fn a_game_of_steam_is_known_with_its_name() {
        let dir = tempfile::tempdir().unwrap();
        let steamapps = steamapps(dir.path(), "GarrysMod", "Garry's Mod");
        let exe = steamapps.join(r"common\garrysmod\bin\win64\gmod.exe");
        assert_eq!(origin_in(&exe, None), Origin::Game);
        assert_eq!(steam(&exe).unwrap().name.as_deref(), Some("Garry's Mod"));
        // No manifest for it: a game all the same, without a name.
        let other = steamapps.join(r"common\Other\other.exe");
        assert_eq!(origin_in(&other, None), Origin::Game);
        assert_eq!(steam(&other).unwrap().name, None);
    }

    #[test]
    fn the_tools_and_the_companions_are_not_games() {
        let common = Path::new(r"Z:\SteamLibrary\steamapps\common");
        for tool in [
            r"Lossless Scaling\LosslessScaling.exe",
            r"wallpaper_engine\bin\ui32.exe",
            r"SteamVR\bin\win64\vrmonitor.exe",
        ] {
            assert_eq!(origin_in(&common.join(tool), None), Origin::Tool, "{tool}");
        }
        for companion in [
            r"Game\Launcher.exe",
            r"Game\UnityCrashHandler64.exe",
            r"Game\EasyAntiCheat\EasyAntiCheat_Setup.exe",
        ] {
            let path = common.join(companion);
            assert_eq!(origin_in(&path, None), Origin::Unknown, "{companion}");
        }
        for elsewhere in [
            r"Z:\SteamLibrary\steamapps\common\stray.exe",
            r"C:\Program Files (x86)\Steam\steam.exe",
            r"C:\common\Game\game.exe",
        ] {
            let path = Path::new(elsewhere);
            assert_eq!(origin_in(path, None), Origin::Unknown, "{elsewhere}");
        }
    }

    #[test]
    fn a_game_of_epic_is_found_in_its_manifests() {
        let dir = tempfile::tempdir().unwrap();
        let item = |file: &str, folder: &str, name: &str, category: &str| {
            let json = serde_json::json!({
                "InstallLocation": folder, "DisplayName": name,
                "AppCategories": ["public", category],
            });
            std::fs::write(dir.path().join(file), json.to_string()).unwrap();
        };
        item("a.item", r"D:\Epic\Fortnite", "Fortnite", "games");
        item("b.item", "D:/Epic/UE_5.7", "Unreal Engine", "engines");
        std::fs::write(dir.path().join("broken.item"), "{").unwrap();
        let epic = Some(dir.path());

        let game = Path::new(r"d:\epic\fortnite\Binaries\Game.exe");
        assert_eq!(origin_in(game, epic), Origin::Game);
        let name = installed(game, epic).unwrap().name;
        assert_eq!(name.as_deref(), Some("Fortnite"));
        let engine = Path::new(r"D:\Epic\UE_5.7\Engine\Unreal.exe");
        assert_eq!(origin_in(engine, epic), Origin::Tool);
        // A folder that only starts the same way.
        let near = Path::new(r"D:\Epic\Fortnite2\Game.exe");
        assert_eq!(origin_in(near, epic), Origin::Unknown);
    }
}
