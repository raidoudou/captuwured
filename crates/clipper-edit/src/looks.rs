//! The user's own looks: `%APPDATA%\Captuwured\looks\*.toml`, one look a
//! file ([`load_looks`], [`save_look`], [`import_look`], [`delete_look`]).
//! The rules are the presets' ([`crate::load_presets`]).

use std::path::{Path, PathBuf};

use clipper_core::library::reserve_path;
use serde::{Deserialize, Serialize};

use crate::look::{Look, LookError, LookValues, MAX_LOOK_NAME, NEUTRAL_TEMPERATURE, builtin_looks};
use crate::mux::rename_to_free_name;

/// Largest look file read: a look is a few hundred bytes; anything larger
/// is not one (and is not read into memory).
pub const MAX_LOOK_BYTES: u64 = 64 * 1024;

/// A look file, as written: `name` and the eight sliders, any of which may
/// be left out (neutral then).
/// (`serde(flatten)` would not refuse unknown fields: they are listed.)
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LookFile {
    name: String,
    #[serde(default)]
    exposure: f64,
    #[serde(default)]
    contrast: f64,
    #[serde(default)]
    saturation: f64,
    #[serde(default)]
    vibrance: f64,
    #[serde(default = "neutral_temperature")]
    temperature: f64,
    #[serde(default)]
    sharpness: f64,
    #[serde(default)]
    vignette: f64,
    #[serde(default)]
    grain: f64,
}

fn neutral_temperature() -> f64 {
    NEUTRAL_TEMPERATURE
}

impl LookFile {
    fn new(name: &str, v: &LookValues) -> LookFile {
        LookFile {
            name: name.into(),
            exposure: v.exposure,
            contrast: v.contrast,
            saturation: v.saturation,
            vibrance: v.vibrance,
            temperature: v.temperature,
            sharpness: v.sharpness,
            vignette: v.vignette,
            grain: v.grain,
        }
    }

    fn values(&self) -> LookValues {
        LookValues {
            exposure: self.exposure,
            contrast: self.contrast,
            saturation: self.saturation,
            vibrance: self.vibrance,
            temperature: self.temperature,
            sharpness: self.sharpness,
            vignette: self.vignette,
            grain: self.grain,
        }
    }
}

/// The look of the TOML `text`, or why it is refused. A name longer than
/// [`MAX_LOOK_NAME`] is read (a file written before the limit stays
/// listed); only a new look's is refused ([`check_new_name`]).
pub fn parse_look(text: &str) -> Result<Look, LookError> {
    let file: LookFile = toml::from_str(text).map_err(|e| LookError::Toml(e.to_string()))?;
    let name = file.name.trim().to_string();
    if name.is_empty() {
        return Err(LookError::EmptyName);
    }
    let values = file.values();
    values.validate()?;
    Ok(Look {
        name,
        values,
        builtin: false,
    })
}

/// Refuses an empty name, or one longer than [`MAX_LOOK_NAME`] characters.
fn check_name_length(name: &str) -> Result<(), LookError> {
    if name.is_empty() {
        return Err(LookError::EmptyName);
    }
    if name.chars().count() > MAX_LOOK_NAME {
        return Err(LookError::NameTooLong { max: MAX_LOOK_NAME });
    }
    Ok(())
}

fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn is_builtin_name(name: &str) -> bool {
    builtin_looks()
        .iter()
        .any(|look| same_name(&look.name, name))
}

/// The text of the look file `path`, refused (its size read first) when
/// larger than [`MAX_LOOK_BYTES`].
fn read_look_file(path: &Path) -> Result<String, LookError> {
    let io = |e: std::io::Error| LookError::Io(e.to_string());
    let size = std::fs::metadata(path).map_err(io)?.len();
    if size > MAX_LOOK_BYTES {
        return Err(LookError::TooLarge {
            size,
            max_kib: MAX_LOOK_BYTES / 1024,
        });
    }
    std::fs::read_to_string(path).map_err(io)
}

fn is_toml(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("toml"))
}

/// A file left out, with the reason.
type Refused = (PathBuf, LookError);

/// No name is kept aside beyond the built-in looks' own.
fn none_reserved(_: &str) -> bool {
    false
}

/// The user looks of `dir` with their files, sorted by name, and the files
/// left out with the reason. A name `reserved` says is kept aside is taken
/// for a built-in look's.
fn user_looks(
    dir: &Path,
    reserved: &dyn Fn(&str) -> bool,
) -> (Vec<(PathBuf, Look)>, Vec<Refused>) {
    let mut errors = Vec::new();
    let mut files: Vec<PathBuf> = match std::fs::read_dir(dir) {
        Ok(entries) => entries
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| is_toml(path) && path.is_file())
            .collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => {
            errors.push((dir.to_path_buf(), LookError::Io(e.to_string())));
            Vec::new()
        }
    };
    files.sort();
    let mut own: Vec<(PathBuf, Look)> = Vec::new();
    for path in files {
        match read_look_file(&path).and_then(|text| parse_look(&text)) {
            Ok(look) if is_builtin_name(&look.name) || reserved(&look.name) => {
                errors.push((path, LookError::NameBuiltin(look.name)));
            }
            Ok(look)
                if own
                    .iter()
                    .any(|(_, other)| same_name(&other.name, &look.name)) =>
            {
                errors.push((path, LookError::NameTaken(look.name)));
            }
            Ok(look) => own.push((path, look)),
            Err(why) => errors.push((path, why)),
        }
    }
    own.sort_by_key(|(_, look)| look.name.to_lowercase());
    (own, errors)
}

/// The looks to choose from: the built-in ones, then the user's own (the
/// `*.toml` of `dir`, `%APPDATA%\Captuwured\looks`) by name. A file that
/// cannot be read, is larger than [`MAX_LOOK_BYTES`], is not a valid look,
/// or gives a name already taken (a built-in look's, or another file's,
/// case aside; files read in the order of their names) is left out and
/// listed with the reason; none stops the others. No folder: the built-in
/// looks alone.
pub fn load_looks(dir: &Path) -> (Vec<Look>, Vec<(PathBuf, LookError)>) {
    load_looks_reserving(dir, &none_reserved)
}

/// [`load_looks`], with more names kept aside: a user look whose name
/// `reserved` accepts (a built-in look's label in another language) is left
/// out as one named as a built-in look ([`LookError::NameBuiltin`]).
pub fn load_looks_reserving(
    dir: &Path,
    reserved: &dyn Fn(&str) -> bool,
) -> (Vec<Look>, Vec<(PathBuf, LookError)>) {
    let (own, errors) = user_looks(dir, reserved);
    let mut looks = builtin_looks();
    looks.extend(own.into_iter().map(|(_, look)| look));
    (looks, errors)
}

/// Refuses `name` for a new user look of `dir`: empty, a built-in look's,
/// or another user look's (case aside).
fn check_new_name(dir: &Path, name: &str) -> Result<(), LookError> {
    check_name_length(name)?;
    if is_builtin_name(name) {
        return Err(LookError::NameBuiltin(name.into()));
    }
    if user_looks(dir, &none_reserved)
        .0
        .iter()
        .any(|(_, look)| same_name(&look.name, name))
    {
        return Err(LookError::NameTaken(name.into()));
    }
    Ok(())
}

/// Device names Windows keeps for itself, whatever the extension.
const RESERVED_STEMS: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// A file stem for the look `name`: the characters Windows refuses become
/// `_`, no dot or space at the end, never a device name.
fn file_stem(name: &str) -> String {
    let stem: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let stem = stem.trim_end_matches(['.', ' ']).trim_start().to_string();
    if stem.is_empty() {
        "look".into()
    } else if RESERVED_STEMS
        .iter()
        .any(|reserved| reserved.eq_ignore_ascii_case(&stem))
    {
        format!("{stem}_")
    } else {
        stem
    }
}

/// Writes `text` into `dir` as `stem.toml`, or ` (2)`, ` (3)`… when that
/// one is taken (a file there is never overwritten): through a `.part`
/// file, then renamed. Returns where it was written.
fn write_new(dir: &Path, stem: &str, text: &str) -> Result<PathBuf, LookError> {
    let io = |e: &dyn std::fmt::Display| LookError::Io(e.to_string());
    std::fs::create_dir_all(dir).map_err(|e| io(&e))?;
    let asked = dir.join(format!("{stem}.toml"));
    let (final_path, part_path) = reserve_path(&asked).map_err(|e| io(&e))?;
    let written = std::fs::write(&part_path, text)
        .map_err(|e| io(&e))
        .and_then(|()| rename_to_free_name(&part_path, &asked, final_path).map_err(|e| io(&e)));
    if written.is_err() {
        let _ = std::fs::remove_file(&part_path);
    }
    written
}

/// « Save as a look »: the sliders `values` under `name` (trimmed), written
/// into `dir`. Refused when the name is empty, a built-in look's or another
/// user look's (case aside), or when a slider is out of its range.
pub fn save_look(dir: &Path, name: &str, values: &LookValues) -> Result<Look, LookError> {
    let name = name.trim();
    check_new_name(dir, name)?;
    values.validate()?;
    let file = LookFile::new(name, values);
    let text = toml::to_string(&file).map_err(|e| LookError::Toml(e.to_string()))?;
    write_new(dir, &file_stem(name), &text)?;
    Ok(Look {
        name: name.into(),
        values: *values,
        builtin: false,
    })
}

/// « Import a look »: the look file `file`, checked, copied into `dir`
/// under its own file name, or ` (2)`, ` (3)`… when that one is taken.
/// Refused, without copying, when it is not a valid look (or larger than
/// [`MAX_LOOK_BYTES`]) or when its name is a built-in look's or another
/// user look's.
pub fn import_look(dir: &Path, file: &Path) -> Result<Look, LookError> {
    let text = read_look_file(file)?;
    let look = parse_look(&text)?;
    check_new_name(dir, &look.name)?;
    let stem = file
        .file_stem()
        .map(|stem| file_stem(&stem.to_string_lossy()))
        .unwrap_or_else(|| "look".into());
    write_new(dir, &stem, &text)?;
    Ok(look)
}

/// Deletes the user look `name` (case aside) of `dir`: its file goes to the
/// recycle bin. A built-in look is never deleted.
pub fn delete_look(dir: &Path, name: &str) -> Result<(), LookError> {
    let name = name.trim();
    if is_builtin_name(name) {
        return Err(LookError::NameBuiltin(name.into()));
    }
    let (own, _) = user_looks(dir, &none_reserved);
    let Some((path, _)) = own
        .into_iter()
        .find(|(_, look)| same_name(&look.name, name))
    else {
        return Err(LookError::NotFound(name.into()));
    };
    recycle(&path)
}

/// Sends `path` to the recycle bin.
fn recycle(path: &Path) -> Result<(), LookError> {
    let report = clipper_library::move_to_recycle_bin(std::slice::from_ref(&path.to_path_buf()))
        .map_err(|e| LookError::Io(e.to_string()))?;
    match report.kept.into_iter().next() {
        Some((_, why)) => Err(LookError::Io(why)),
        None => Ok(()),
    }
}

/// Where the look file named `file` is in `dir`: `file` is a bare `.toml`
/// file name (no folder, no `..`) of a file that is there; anything else is
/// [`LookError::FileNotFound`].
fn look_file(dir: &Path, file: &str) -> Result<PathBuf, LookError> {
    let bare = Path::new(file)
        .file_name()
        .is_some_and(|name| name.to_str() == Some(file));
    let path = dir.join(file);
    if bare && is_toml(&path) && path.is_file() {
        Ok(path)
    } else {
        Err(LookError::FileNotFound(file.into()))
    }
}

/// Deletes the look file named `file` of `dir`, whatever is in it (a file
/// left out of the looks cannot be deleted by a name): it goes to the
/// recycle bin. See [`look_file`] for what `file` may be.
pub fn delete_look_file(dir: &Path, file: &str) -> Result<(), LookError> {
    recycle(&look_file(dir, file)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, file: &str, text: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join(file), text).unwrap();
    }

    fn names(looks: &[Look]) -> Vec<&str> {
        looks.iter().map(|look| look.name.as_str()).collect()
    }

    const BUILTIN: [&str; 6] = [
        "Neutral",
        "Vivid",
        "Cinema",
        "Cold",
        "Warm",
        "Black and white",
    ];

    #[test]
    fn a_valid_file_is_read() {
        let look = parse_look("name = \" Mon look \"\ncontrast = 0.3\ntemperature = 5000").unwrap();
        assert_eq!(
            look,
            Look {
                name: "Mon look".into(),
                values: LookValues {
                    contrast: 0.3,
                    temperature: 5000.0,
                    ..LookValues::default()
                },
                builtin: false,
            }
        );
        assert!(matches!(
            parse_look("contrast = 0.3"),
            Err(LookError::Toml(_))
        ));
        assert!(matches!(
            parse_look("name = \"A\"\ncontrast = 0.3\nbrightness = 1"),
            Err(LookError::Toml(_))
        ));
        assert_eq!(parse_look("name = \"  \""), Err(LookError::EmptyName));
        // A long name is read: only a new look's is refused.
        let long = format!("name = \"{}\"", "a".repeat(MAX_LOOK_NAME + 1));
        assert_eq!(parse_look(&long).unwrap().name.len(), MAX_LOOK_NAME + 1);
        assert_eq!(
            parse_look("name = \"A\"\ngrain = 2"),
            Err(LookError::OutOfRange {
                field: "grain",
                min: 0.0,
                max: 1.0
            })
        );
    }

    #[test]
    fn user_looks_follow_the_builtins_sorted() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("looks");
        write(&dir, "z.toml", "name = \"Arcade\"\nsaturation = 0.5");
        write(&dir, "a.toml", "name = \"zombie\"\ngrain = 0.4");
        write(&dir, "m.toml", "name = \"Moody\"\nexposure = -0.5");
        write(&dir, "notes.txt", "name = \"Notes\"");
        let (looks, errors) = load_looks(&dir);
        let mut wanted = BUILTIN.to_vec();
        wanted.extend(["Arcade", "Moody", "zombie"]);
        assert_eq!(names(&looks), wanted);
        assert!(looks[..6].iter().all(|look| look.builtin));
        assert!(looks[6..].iter().all(|look| !look.builtin));
        assert!(errors.is_empty(), "{errors:?}");

        // A file whose name is longer than a new look's may be stays listed.
        let long = "L".repeat(MAX_LOOK_NAME + 1);
        write(
            &dir,
            "long.toml",
            &format!("name = \"{long}\"\nexposure = 0.5"),
        );
        let (looks, errors) = load_looks(&dir);
        assert!(looks.iter().any(|look| look.name == long));
        assert!(errors.is_empty(), "{errors:?}");
        // Imported, it is a new look: refused.
        let other = temp.path().join("other");
        assert_eq!(
            import_look(&other, &dir.join("long.toml")),
            Err(LookError::NameTooLong { max: MAX_LOOK_NAME })
        );

        // No folder: the built-in looks alone.
        let (looks, errors) = load_looks(&temp.path().join("none"));
        assert_eq!(looks, builtin_looks());
        assert!(errors.is_empty());
    }

    #[test]
    fn a_bad_or_duplicate_file_is_skipped_and_listed() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        write(dir, "a.toml", "name = \"Arcade\"\nsaturation = 0.5");
        write(dir, "b.toml", "name = \"ARCADE\"\nsaturation = 0.1");
        write(dir, "c.toml", "name = \"cinema\"");
        write(dir, "d.toml", "name = \"Hot\"\ntemperature = 1000");
        write(dir, "e.toml", "not toml at all");
        let big = format!("name = \"Big\"\n{}\n", "#".repeat(MAX_LOOK_BYTES as usize));
        write(dir, "f.toml", &big);
        let (looks, errors) = load_looks(dir);
        let mut wanted = BUILTIN.to_vec();
        wanted.push("Arcade");
        assert_eq!(names(&looks), wanted);
        let errors: Vec<(String, LookError)> = errors
            .into_iter()
            .map(|(path, why)| (path.file_name().unwrap().to_string_lossy().into(), why))
            .collect();
        assert_eq!(errors.len(), 5, "{errors:?}");
        assert_eq!(
            errors[0],
            ("b.toml".into(), LookError::NameTaken("ARCADE".into()))
        );
        assert_eq!(
            errors[1],
            ("c.toml".into(), LookError::NameBuiltin("cinema".into()))
        );
        assert_eq!(
            errors[2],
            (
                "d.toml".into(),
                LookError::OutOfRange {
                    field: "temperature",
                    min: 2000.0,
                    max: 12000.0
                }
            )
        );
        assert!(matches!(errors[3], (ref f, LookError::Toml(_)) if f == "e.toml"));
        assert_eq!(
            errors[4],
            (
                "f.toml".into(),
                LookError::TooLarge {
                    size: big.len() as u64,
                    max_kib: 64
                }
            )
        );
    }

    #[test]
    fn a_builtin_name_cannot_be_saved_or_imported() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("looks");
        let values = LookValues {
            contrast: 0.5,
            ..LookValues::default()
        };
        assert_eq!(
            save_look(&dir, " black AND white ", &values),
            Err(LookError::NameBuiltin("black AND white".into()))
        );
        let picked = temp.path().join("picked");
        write(&picked, "vivid.toml", "name = \"VIVID\"\ncontrast = 0.5");
        assert_eq!(
            import_look(&dir, &picked.join("vivid.toml")),
            Err(LookError::NameBuiltin("VIVID".into()))
        );
        assert!(!dir.exists() || std::fs::read_dir(&dir).unwrap().next().is_none());
        // Nor deleted.
        assert_eq!(
            delete_look(&dir, "Neutral"),
            Err(LookError::NameBuiltin("Neutral".into()))
        );
        assert_eq!(
            delete_look(&dir, "Nothing"),
            Err(LookError::NotFound("Nothing".into()))
        );
    }

    #[test]
    fn a_saved_look_reads_back_equal() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("looks");
        let values = LookValues {
            exposure: -0.75,
            contrast: 0.15,
            saturation: -1.0,
            vibrance: 0.3,
            temperature: 4800.0,
            sharpness: 0.3,
            vignette: 0.35,
            grain: 0.1,
        };
        let saved = save_look(&dir, "  Night: <raid> ", &values).unwrap();
        assert_eq!(saved.name, "Night: <raid>");
        assert!(!saved.builtin);
        let (looks, errors) = load_looks(&dir);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(looks.last(), Some(&saved));
        let files: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(files, ["Night_ _raid_.toml"]);

        // The same name again: refused; out-of-range sliders: refused.
        assert_eq!(
            save_look(&dir, "night: <RAID>", &values),
            Err(LookError::NameTaken("night: <RAID>".into()))
        );
        let bad = LookValues {
            vignette: 2.0,
            ..values
        };
        assert!(matches!(
            save_look(&dir, "Other", &bad),
            Err(LookError::OutOfRange {
                field: "vignette",
                ..
            })
        ));
        assert_eq!(save_look(&dir, " ", &values), Err(LookError::EmptyName));
        // At most 64 characters (not bytes).
        assert_eq!(
            save_look(&dir, &"é".repeat(MAX_LOOK_NAME + 1), &values),
            Err(LookError::NameTooLong { max: MAX_LOOK_NAME })
        );
        assert!(save_look(&dir, &"é".repeat(MAX_LOOK_NAME), &values).is_ok());

        // Another name whose file name is the same: written beside it.
        let other = save_look(&dir, "Night? <raid>", &LookValues::default()).unwrap();
        assert!(dir.join("Night_ _raid_ (2).toml").is_file());
        let (looks, _) = load_looks(&dir);
        assert!(looks.contains(&other));
        assert!(
            std::fs::read_dir(&dir).unwrap().all(|e| !e
                .unwrap()
                .file_name()
                .to_string_lossy()
                .ends_with(".part"))
        );
    }

    #[test]
    fn import_copies_without_overwriting() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("looks");
        let picked = temp.path().join("picked");
        let arcade = "name = \"Arcade\"\nsaturation = 0.5\n";
        write(&picked, "mine.toml", arcade);
        let look = import_look(&dir, &picked.join("mine.toml")).unwrap();
        assert_eq!(look.name, "Arcade");
        assert_eq!(
            std::fs::read_to_string(dir.join("mine.toml")).unwrap(),
            arcade
        );

        let moody = "name = \"Moody\"\nexposure = -0.5\n";
        write(&picked, "mine.toml", moody);
        import_look(&dir, &picked.join("mine.toml")).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("mine.toml")).unwrap(),
            arcade
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("mine (2).toml")).unwrap(),
            moody
        );

        // The same look again: its name is taken, nothing is copied.
        assert_eq!(
            import_look(&dir, &picked.join("mine.toml")),
            Err(LookError::NameTaken("Moody".into()))
        );
        let big = format!("name = \"Big\"\n{}\n", "#".repeat(MAX_LOOK_BYTES as usize));
        write(&picked, "big.toml", &big);
        assert!(matches!(
            import_look(&dir, &picked.join("big.toml")),
            Err(LookError::TooLarge { .. })
        ));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
    }

    #[test]
    fn more_names_can_be_kept_aside() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        write(dir, "froid.toml", "name = \"Froid\"\ntemperature = 9000");
        write(dir, "moody.toml", "name = \"Moody\"\nexposure = -0.5");
        let french = |name: &str| name.eq_ignore_ascii_case("froid");
        let (looks, errors) = load_looks_reserving(dir, &french);
        assert_eq!(names(&looks)[6..], ["Moody"]);
        assert_eq!(
            errors,
            [(
                dir.join("froid.toml"),
                LookError::NameBuiltin("Froid".into())
            )]
        );
        // Without them it is a look as any other.
        assert_eq!(names(&load_looks(dir).0)[6..], ["Froid", "Moody"]);
    }

    #[test]
    fn only_a_look_file_of_the_folder_is_deleted_by_its_file_name() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("looks");
        write(&dir, "bad.toml", "not toml at all");
        write(&dir, "notes.txt", "not a look");
        write(temp.path(), "outside.toml", "name = \"Outside\"");
        std::fs::create_dir_all(dir.join("folder.toml")).unwrap();
        assert_eq!(look_file(&dir, "bad.toml"), Ok(dir.join("bad.toml")));
        assert_eq!(look_file(&dir, "BAD.TOML"), Ok(dir.join("BAD.TOML")));
        for file in [
            "",
            ".",
            "..",
            "none.toml",
            "notes.txt",
            "folder.toml",
            "../outside.toml",
            "..\\outside.toml",
            "sub/bad.toml",
            "bad.toml/",
        ] {
            assert_eq!(
                delete_look_file(&dir, file),
                Err(LookError::FileNotFound(file.into())),
                "{file:?}"
            );
        }
        let whole = dir.join("bad.toml").to_string_lossy().into_owned();
        assert_eq!(
            delete_look_file(&dir, &whole),
            Err(LookError::FileNotFound(whole.clone()))
        );
        assert!(dir.join("bad.toml").is_file());
        assert!(temp.path().join("outside.toml").is_file());
    }

    /// Goes through the desktop shell and leaves a file in the recycle bin:
    /// run on demand with `cargo test -p clipper-edit delete_look -- --ignored`.
    #[test]
    #[ignore = "needs desktop shell; leaves a file in the recycle bin"]
    fn a_look_file_left_out_goes_to_the_recycle_bin() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("looks");
        write(&dir, "captuwured-delete_look-test.toml", "not toml at all");
        delete_look_file(&dir, "captuwured-delete_look-test.toml").unwrap();
        assert!(!dir.join("captuwured-delete_look-test.toml").exists());
    }

    /// Goes through the desktop shell and leaves a file in the recycle bin:
    /// run on demand with `cargo test -p clipper-edit delete_look -- --ignored`.
    #[test]
    #[ignore = "needs desktop shell; leaves a file in the recycle bin"]
    fn a_deleted_look_goes_to_the_recycle_bin() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("looks");
        save_look(&dir, "Captuwured delete_look test", &LookValues::default()).unwrap();
        delete_look(&dir, "captuwured DELETE_LOOK test").unwrap();
        assert_eq!(load_looks(&dir).0, builtin_looks());
    }
}
