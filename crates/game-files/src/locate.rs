//! Finding the installed game: `--game-dir`, else the `VERA.INI` that vera20k keeps.
//!
//! The project has no configuration of its own, and never writes that file.

use std::fmt;
use std::path::{Path, PathBuf};

const SETTINGS_FILE: &str = "VERA.INI";
const SETTINGS_SECTION: &[u8] = b"Paths";
const SETTINGS_KEY: &[u8] = b"GameDir";
/// vera20k's folder among the user's application data.
const VERA_FOLDER: &str = "VERA20k";
/// The archive every installation has.
pub(crate) const MAIN_ARCHIVE: &str = "ra2.mix";
const BYTE_ORDER_MARK: &[u8] = b"\xef\xbb\xbf";

/// Where the path to the game may come from, in the order it is looked for.
#[derive(Debug, Clone)]
pub struct Places {
    /// `--game-dir`.
    pub flag: Option<PathBuf>,
    pub working_dir: PathBuf,
    /// vera20k's settings folder, if the system has a place for it.
    pub vera_dir: Option<PathBuf>,
}

impl Places {
    /// The places of this process.
    pub fn new(flag: Option<PathBuf>) -> Places {
        Places {
            flag,
            working_dir: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            vera_dir: application_data().map(|dir| dir.join(VERA_FOLDER)),
        }
    }
}

#[cfg(windows)]
fn application_data() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
}

#[cfg(not(windows))]
fn application_data() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .or_else(|| Some(std::env::home_dir()?.join(".local/share")))
}

/// Why the game was not found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocateError {
    /// Nothing names a folder; the settings files looked for.
    NoPath { looked_in: Vec<PathBuf> },
    /// The named folder is not the game. `named_by` is the settings file, `None` for the flag.
    NotTheGame {
        dir: PathBuf,
        named_by: Option<PathBuf>,
    },
    /// A settings file that could not be read.
    BadFile { file: PathBuf, message: String },
}

impl fmt::Display for LocateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LocateError::NoPath { looked_in } => {
                writeln!(f, "The game was not found: no GameDir in")?;
                for file in looked_in {
                    writeln!(f, "{}", file.display())?;
                }
                write!(f, "Start the program with --game-dir <folder of the game>")
            }
            LocateError::NotTheGame { dir, named_by } => {
                match named_by {
                    Some(file) => write!(f, "{} names", file.display())?,
                    None => write!(f, "--game-dir names")?,
                }
                write!(
                    f,
                    " {}, but there is no {MAIN_ARCHIVE} in it",
                    dir.display()
                )
            }
            LocateError::BadFile { file, message } => {
                write!(f, "{}: {message}", file.display())
            }
        }
    }
}

impl std::error::Error for LocateError {}

/// The game's folder. The first place that names one decides, even when that folder is wrong.
pub fn locate(places: &Places) -> Result<PathBuf, LocateError> {
    if let Some(dir) = &places.flag {
        return check(dir.clone(), None);
    }
    let mut looked_in = Vec::new();
    for folder in std::iter::once(&places.working_dir).chain(&places.vera_dir) {
        let Some(file) = find_file(folder, SETTINGS_FILE) else {
            looked_in.push(folder.join(SETTINGS_FILE));
            continue;
        };
        let found = std::fs::read(&file)
            .map_err(|e| format!("cannot read: {e}"))
            .and_then(|bytes| game_dir(&bytes, folder));
        match found {
            Ok(Some(dir)) => return check(dir, Some(file)),
            Ok(None) => looked_in.push(file),
            Err(message) => return Err(LocateError::BadFile { file, message }),
        }
    }
    Err(LocateError::NoPath { looked_in })
}

fn check(dir: PathBuf, named_by: Option<PathBuf>) -> Result<PathBuf, LocateError> {
    if find_file(&dir, MAIN_ARCHIVE).is_some() {
        Ok(dir)
    } else {
        Err(LocateError::NotTheGame { dir, named_by })
    }
}

/// The file with this name in `dir`, ignoring ASCII case; an exact match wins.
pub(crate) fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    let exact = dir.join(name);
    if exact.is_file() {
        return Some(exact);
    }
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().eq_ignore_ascii_case(name))
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .collect();
    found.sort();
    found.into_iter().next()
}

/// `[Paths] GameDir` of a settings file in `folder`, as vera20k reads it: names ignore case, `;`
/// starts a comment unless the value is in quotes, and a relative path counts from `folder`.
/// `None` when it is absent or empty. Other lines may hold any bytes.
fn game_dir(bytes: &[u8], folder: &Path) -> Result<Option<PathBuf>, String> {
    let bytes = bytes.strip_prefix(BYTE_ORDER_MARK).unwrap_or(bytes);
    let mut in_section = false;
    let mut value = None;
    for line in bytes.split(|&byte| byte == b'\n') {
        let line = line.trim_ascii();
        if let Some(rest) = line.strip_prefix(b"[") {
            let name = rest.split(|&byte| byte == b']').next().unwrap_or(rest);
            in_section = name.trim_ascii().eq_ignore_ascii_case(SETTINGS_SECTION);
        } else if in_section && let Some(equals) = line.iter().position(|&byte| byte == b'=') {
            let (key, rest) = (&line[..equals], &line[equals + 1..]);
            if key.trim_ascii().eq_ignore_ascii_case(SETTINGS_KEY) {
                value = Some(rest.trim_ascii());
            }
        }
    }
    let Some(value) = value else {
        return Ok(None);
    };
    let value = match value.strip_prefix(b"\"") {
        Some(quoted) => {
            let end = quoted.iter().position(|&byte| byte == b'"');
            &quoted[..end.ok_or("the quote of GameDir is not closed")?]
        }
        None => value
            .split(|&byte| byte == b';')
            .next()
            .unwrap_or(value)
            .trim_ascii(),
    };
    let value = std::str::from_utf8(value).map_err(|_| "GameDir is not UTF-8 text")?;
    Ok((!value.is_empty()).then(|| folder.join(value)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder for one test, removed at its end.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let dir = std::env::temp_dir().join(format!("locate-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Folder(dir)
        }

        /// A folder inside that is the game.
        fn game(&self, name: &str) -> PathBuf {
            let dir = self.0.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("RA2.MIX"), b"").unwrap();
            dir
        }

        /// A folder inside with a settings file that names `game`.
        fn settings(&self, name: &str, game: &str) -> PathBuf {
            let dir = self.0.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("Vera.ini"), format!("[Paths]\nGameDir={game}\n")).unwrap();
            dir
        }
    }

    /// Whether a message names the settings file in `dir`, in whatever case: on Windows the file
    /// opens by the name looked for, elsewhere by the one it has.
    fn names_settings(message: &str, dir: &Path) -> bool {
        let file = dir.join(SETTINGS_FILE);
        let file = file.to_str().unwrap().to_lowercase();
        message.to_lowercase().contains(&file)
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_flag_wins_then_the_working_folder_then_the_vera_folder() {
        let folder = Folder::new("order");
        let [flag, working, vera] = ["a", "b", "c"].map(|name| folder.game(name));
        let mut places = Places {
            flag: Some(flag.clone()),
            working_dir: folder.settings("working", working.to_str().unwrap()),
            vera_dir: Some(folder.settings("vera", vera.to_str().unwrap())),
        };
        assert_eq!(locate(&places).unwrap(), flag);
        places.flag = None;
        assert_eq!(locate(&places).unwrap(), working);
        std::fs::remove_file(places.working_dir.join("Vera.ini")).unwrap();
        assert_eq!(locate(&places).unwrap(), vera);
    }

    #[test]
    fn a_file_without_a_path_is_passed_over() {
        let folder = Folder::new("empty");
        let game = folder.game("game");
        let places = Places {
            flag: None,
            working_dir: folder.settings("working", ""),
            vera_dir: Some(folder.settings("vera", game.to_str().unwrap())),
        };
        assert_eq!(locate(&places).unwrap(), game);
    }

    #[test]
    fn values_are_read_as_vera_reads_them() {
        let folder = Path::new("/settings");
        let cases: [(&[u8], &str); 7] = [
            (
                b"[paths]\r\ngamedir = /g/Command & Conquer \r\n",
                "/g/Command & Conquer",
            ),
            ("[Paths]\nGameDir=/g/Гра ; my copy\n".as_bytes(), "/g/Гра"),
            (b"[Paths]\nGameDir=\"/g/a;b \"\n", "/g/a;b "),
            (b"[Paths]\nGameDir=\"/g\" ; note\n", "/g"),
            (b"[Paths]\nGameDir=games/ra2\n", "/settings/games/ra2"),
            (
                b"[VERA]\nGameDir=/no\n[X]\nName=\xff\xfe\n[Paths]\nGameDir=/yes\n",
                "/yes",
            ),
            (b"\xef\xbb\xbf[Paths]\nGameDir=/g\n", "/g"),
        ];
        for (bytes, expected) in cases {
            let found = game_dir(bytes, folder).unwrap();
            assert_eq!(
                found.as_deref(),
                Some(Path::new(expected)),
                "{:?}",
                String::from_utf8_lossy(bytes)
            );
        }
    }

    #[test]
    fn a_value_that_cannot_be_read_names_the_file() {
        for bytes in [
            &b"[Paths]\nGameDir=\"/g\n"[..],
            b"[Paths]\nGameDir=/g/\xff\xfe\n",
        ] {
            assert!(game_dir(bytes, Path::new("/settings")).is_err());
        }
        let folder = Folder::new("unclosed");
        let working_dir = folder.settings("working", "\"/g");
        let places = Places {
            flag: None,
            working_dir: working_dir.clone(),
            vera_dir: None,
        };
        let message = locate(&places).unwrap_err().to_string();
        assert!(names_settings(&message, &working_dir), "{message}");
    }

    #[test]
    fn a_folder_that_is_not_the_game_names_its_source() {
        let folder = Folder::new("wrong");
        let good = folder.game("good");
        let working_dir = folder.settings("working", "/no/such/game");
        let mut places = Places {
            flag: None,
            working_dir: working_dir.clone(),
            vera_dir: Some(folder.settings("vera", good.to_str().unwrap())),
        };
        let message = locate(&places).unwrap_err().to_string();
        assert!(message.contains("/no/such/game"), "{message}");
        assert!(names_settings(&message, &working_dir), "{message}");
        places.flag = Some("/other".into());
        let message = locate(&places).unwrap_err().to_string();
        assert!(message.contains("/other"), "{message}");
        assert!(message.contains("--game-dir"), "{message}");
    }

    #[test]
    fn with_no_path_the_message_helps() {
        let folder = Folder::new("none");
        let places = Places {
            flag: None,
            working_dir: folder.0.join("here"),
            vera_dir: Some(folder.0.join("there")),
        };
        let message = locate(&places).unwrap_err().to_string();
        for part in ["here", "there", "--game-dir"] {
            assert!(message.contains(part), "{message}");
        }
    }
}
