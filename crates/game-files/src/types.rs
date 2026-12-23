//! The types of overlays and terrain objects: their pictures, from the rules and art INI files,
//! and how the pictures are placed.

use std::collections::HashMap;

use ini::{Ini, Section};
use shp::Shp;

use crate::game::{Files, GameError};
use crate::theater::PaletteKind;

/// The letter that stands for every theater in the pictures of `NewTheater=yes` types.
pub(crate) const GENERIC_LETTER: char = 'G';

const BRIDGES: [&str; 3] = ["BRIDGE1", "BRIDGEB1", "RAILBRDG1"];
/// Bridges in the other direction.
const CROSS_BRIDGES: [&str; 3] = ["BRIDGE2", "BRIDGEB2", "RAILBRDG2"];
/// Levels a bridge deck is above its cell.
const BRIDGE_HEIGHT: u8 = 4;
const LOW_BRIDGE_PREFIX: &str = "LOBRD";
const CRATES: [&str; 2] = ["CRATE", "WCRATE"];
/// Types that show the frame after the one their data names.
const SHIFTED: [&str; 7] = [
    "BRIDGEB2", "TIB02", "TIB14", "TIB2_02", "TIB2_14", "TIB3_02", "TIB3_14",
];

/// How a type's picture is placed on its cell. This is not in the game's files; the values
/// follow WorldAlteringEditor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placing {
    pub palette: PaletteKind,
    /// Pixels the picture is moved down from the cell's centre.
    pub y_offset: i32,
    /// Levels above the cell; the picture counts as that much nearer.
    pub height: u8,
    /// Whether the second half of the frames are shadows.
    pub shadow: bool,
    /// Added to the frame an overlay's data names, round the body frames.
    pub frame_shift: u8,
}

const PLAIN: Placing = Placing {
    palette: PaletteKind::Tiles,
    y_offset: 0,
    height: 0,
    shadow: true,
    frame_shift: 0,
};

/// An INI file whose sections are found ignoring case.
pub(crate) struct Sections {
    ini: Ini,
    /// Upper-case names to the names in the file; the first of equal ones.
    names: HashMap<String, String>,
}

impl Sections {
    fn new(ini: Ini) -> Sections {
        let mut names = HashMap::new();
        for section in ini.sections() {
            names
                .entry(section.name.to_uppercase())
                .or_insert_with(|| section.name.clone());
        }
        Sections { ini, names }
    }

    pub(crate) fn get(&self, name: &str) -> Option<&Section> {
        self.ini
            .section(name)
            .or_else(|| self.ini.section(self.names.get(&name.to_uppercase())?))
    }

    pub(crate) fn value(&self, section: &str, key: &str) -> Option<&str> {
        self.get(section)?
            .get(key)
            .filter(|value| !value.is_empty())
    }

    pub(crate) fn is_yes(&self, section: &str, key: &str) -> bool {
        self.value(section, key).is_some_and(|value| {
            ["yes", "true", "1"]
                .iter()
                .any(|yes| value.eq_ignore_ascii_case(yes))
        })
    }

    pub(crate) fn number(&self, section: &str, key: &str) -> Option<i32> {
        self.value(section, key)?.parse().ok()
    }
}

/// The rules and art of the game, with a map's own rules laid over them.
pub struct Types {
    pub(crate) rules: Sections,
    pub(crate) art: Sections,
    /// The overlay types in the order that numbers them.
    overlays: Vec<String>,
}

impl Types {
    pub fn load(files: &Files, map: &Ini) -> Result<Types, GameError> {
        let suffix = if files.has_yuri() { "md" } else { "" };
        let read = |name: &str| {
            let name = format!("{name}{suffix}.ini");
            files
                .read(&name)
                .map(|bytes| Ini::parse(&bytes))
                .ok_or_else(|| files.missing(&name))
        };
        let mut rules = read("rules")?;
        rules.overlay(map);
        let overlays = rules
            .section("OverlayTypes")
            .into_iter()
            .flat_map(Section::entries)
            .map(|(_, name)| name.to_string())
            .collect();
        Ok(Types {
            rules: Sections::new(rules),
            art: Sections::new(read("art")?),
            overlays,
        })
    }

    /// The type a map's overlay number means.
    pub fn overlay_name(&self, number: u8) -> Option<&str> {
        self.overlays.get(usize::from(number)).map(String::as_str)
    }

    pub fn overlay_placing(&self, name: &str) -> Placing {
        let is_one_of = |names: &[&str]| names.iter().any(|one| one.eq_ignore_ascii_case(name));
        let placing = if self.rules.is_yes(name, "Tiberium") {
            Placing {
                palette: PaletteKind::Objects,
                y_offset: -12,
                ..PLAIN
            }
        } else if self.rules.is_yes(name, "Wall") {
            Placing {
                palette: PaletteKind::Units,
                y_offset: -12,
                ..PLAIN
            }
        } else if is_one_of(&CRATES) {
            Placing {
                y_offset: -12,
                ..PLAIN
            }
        } else if is_one_of(&BRIDGES) {
            Placing {
                y_offset: -16,
                height: BRIDGE_HEIGHT,
                shadow: false,
                ..PLAIN
            }
        } else if is_one_of(&CROSS_BRIDGES) {
            Placing {
                y_offset: -31,
                height: BRIDGE_HEIGHT,
                shadow: false,
                ..PLAIN
            }
        } else if name.to_uppercase().starts_with(LOW_BRIDGE_PREFIX) {
            Placing { height: 1, ..PLAIN }
        } else if self
            .rules
            .value(name, "Land")
            .is_some_and(|land| land.eq_ignore_ascii_case("Railroad"))
        {
            Placing {
                y_offset: -1,
                ..PLAIN
            }
        } else {
            PLAIN
        };
        Placing {
            frame_shift: is_one_of(&SHIFTED).into(),
            ..placing
        }
    }

    /// The placing of a terrain object, such as a tree.
    pub fn object_placing(&self, name: &str) -> Placing {
        if self.rules.is_yes(name, "SpawnsTiberium") {
            Placing {
                palette: PaletteKind::Units,
                y_offset: -9,
                ..PLAIN
            }
        } else {
            PLAIN
        }
    }

    /// The name of a type's picture.
    pub(crate) fn picture<'a>(&'a self, name: &'a str) -> &'a str {
        self.rules.value(name, "Image").unwrap_or(name)
    }

    /// The picture of an overlay type; `None` when the game has no such file.
    pub fn overlay_picture(&self, files: &Files, name: &str) -> Result<Option<Shp>, String> {
        let picture = self.picture(name);
        let theater = files.theater();
        if self.art.is_yes(picture, "Theater") {
            return read_picture(files, &[format!("{picture}.{}", theater.extension)]);
        }
        let plain = format!("{picture}.shp");
        if self.art.is_yes(picture, "NewTheater") {
            let [own, generic] =
                [theater.letter, GENERIC_LETTER].map(|letter| with_second_letter(&plain, letter));
            return read_picture(files, &[own, generic, plain]);
        }
        read_picture(files, &[plain])
    }

    /// The picture of a terrain object; `None` when the game has no such file.
    pub fn object_picture(&self, files: &Files, name: &str) -> Result<Option<Shp>, String> {
        let extension = files.theater().extension;
        read_picture(files, &[format!("{}.{extension}", self.picture(name))])
    }
}

pub(crate) fn with_second_letter(name: &str, letter: char) -> String {
    name.chars()
        .enumerate()
        .map(|(at, own)| if at == 1 { letter } else { own })
        .collect()
}

/// The first of these files the game has.
pub(crate) fn read_picture(files: &Files, names: &[String]) -> Result<Option<Shp>, String> {
    let found = names
        .iter()
        .find_map(|name| Some((files.read(name)?, name)));
    let Some((bytes, name)) = found else {
        return Ok(None);
    };
    shp::parse(&bytes)
        .map(Some)
        .map_err(|e| format!("{}: {e}", name.to_lowercase()))
}
