//! The archives of an installed game, and the order they are searched in.

use std::fmt;
use std::path::{Path, PathBuf};

use mix::Archive;

use crate::locate::{MAIN_ARCHIVE, find_file};
use crate::theaters::TheaterKind;

const YURI_ARCHIVE: &str = "ra2md.mix";
/// Patches are `expandmd99.mix` down to `expandmd00.mix`; the highest number wins.
const LAST_PATCH: u32 = 99;
/// Nested archives every theater uses, without the extension, the first searched first.
const COMMON_ARCHIVES: [&str; 12] = [
    "cachemd", "localmd", "conqmd", "genermd", "isogenmd", "ntrlmd", "cache", "local", "conquer",
    "generic", "isogen", "neutral",
];

/// Why the game's files cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameError(pub String);

impl fmt::Display for GameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for GameError {}

/// An open installation.
pub struct Game {
    /// The archives in the game's folder with their names, the first searched first.
    archives: Vec<(String, Archive)>,
    has_yuri: bool,
    /// One line per patch that could not be read: `<file>: <error>`.
    pub warnings: Vec<String>,
}

impl Game {
    /// Opens the archives in the game's folder. A patch that cannot be read is a warning, one of
    /// the main archives an error.
    pub fn open(dir: &Path) -> Result<Game, GameError> {
        let open = |path: PathBuf| {
            Archive::open(&path).map_err(|e| GameError(format!("{}: {e}", path.display())))
        };
        let mut archives = Vec::new();
        let mut warnings = Vec::new();
        for number in (0..=LAST_PATCH).rev() {
            let name = format!("expandmd{number:02}.mix");
            match find_file(dir, &name).map(open) {
                Some(Ok(archive)) => archives.push((name, archive)),
                Some(Err(GameError(message))) => warnings.push(message),
                None => {}
            }
        }
        let yuri = find_file(dir, YURI_ARCHIVE).map(open).transpose()?;
        let has_yuri = yuri.is_some();
        archives.extend(yuri.map(|archive| (YURI_ARCHIVE.to_string(), archive)));
        let main = find_file(dir, MAIN_ARCHIVE)
            .ok_or_else(|| GameError(format!("{}: no {MAIN_ARCHIVE}", dir.display())))?;
        archives.push((MAIN_ARCHIVE.to_string(), open(main)?));
        Ok(Game {
            archives,
            has_yuri,
            warnings,
        })
    }

    /// Whether Yuri's Revenge is installed.
    pub fn has_yuri(&self) -> bool {
        self.has_yuri
    }

    /// The files a map of this theater uses. Archives of other theaters are left out: some files,
    /// such as the snow walls, have a common name there.
    pub fn files(&self, theater: &'static TheaterKind) -> Result<Files, GameError> {
        if theater.yuri_only && !self.has_yuri {
            return Err(GameError(format!(
                "The theater {} needs Yuri's Revenge, and there is no {YURI_ARCHIVE}",
                theater.id
            )));
        }
        let mut archives = Vec::new();
        let mut warnings = self.warnings.clone();
        for (outer, archive) in &self.archives {
            for name in theater.archives.iter().chain(&COMMON_ARCHIVES) {
                let path = format!("{outer}/{name}.mix");
                match archive.nested(&format!("{name}.mix")) {
                    Some(Ok(nested)) => archives.push((path, nested)),
                    Some(Err(e)) => warnings.push(format!("{path}: {e}")),
                    None => {}
                }
            }
            archives.push((outer.clone(), archive.clone()));
        }
        Ok(Files {
            archives,
            theater,
            has_yuri: self.has_yuri,
            warnings,
        })
    }
}

/// The files of the game for maps of one theater.
pub struct Files {
    /// With their names, the first searched first.
    archives: Vec<(String, Archive)>,
    theater: &'static TheaterKind,
    has_yuri: bool,
    /// Those of the [`Game`], and one line per nested archive that could not be read:
    /// `<archive>/<name>: <error>`.
    pub warnings: Vec<String>,
}

impl Files {
    /// The first file with this name, ignoring case. One that cannot be read is passed over.
    pub fn read(&self, name: &str) -> Option<Vec<u8>> {
        self.archives
            .iter()
            .find_map(|(_, archive)| archive.read(name)?.ok())
    }

    /// Why `read` found no file with this name, with the archives that could not be read, as it
    /// may be in one of them.
    pub fn missing(&self, name: &str) -> GameError {
        let mut lines: Vec<String> = self
            .archives
            .iter()
            .filter_map(|(path, archive)| {
                let error = archive.read(name)?.err()?;
                Some(format!("{path}/{name}: {error}"))
            })
            .collect();
        if lines.is_empty() {
            lines.push(format!("The game's archives have no {name}"));
        }
        lines.extend_from_slice(&self.warnings);
        GameError(lines.join("\n"))
    }

    /// Whether Yuri's Revenge is installed.
    pub fn has_yuri(&self) -> bool {
        self.has_yuri
    }

    pub fn theater(&self) -> &'static TheaterKind {
        self.theater
    }
}
