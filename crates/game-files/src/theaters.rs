//! The six theaters: how their files are named and which archives hold them.

/// What sets the files of one theater apart.
#[derive(Debug, PartialEq, Eq)]
pub struct TheaterKind {
    /// The value a map writes in `[Map] Theater=`.
    pub id: &'static str,
    /// The extension of tiles and of pictures drawn for this theater.
    pub extension: &'static str,
    /// The second letter of the pictures of `NewTheater=yes` types.
    pub letter: char,
    /// The tile catalogue without its extension; Yuri's Revenge adds `md`.
    pub tiles_ini: &'static str,
    /// Tiles, objects, units; without the extension.
    pub palettes: [&'static str; 3],
    /// Its nested archives without the extension, the first searched first.
    pub archives: &'static [&'static str],
    /// Only Yuri's Revenge has it.
    pub yuri_only: bool,
}

static THEATERS: [TheaterKind; 6] = [
    TheaterKind {
        id: "TEMPERATE",
        extension: "tem",
        letter: 'T',
        tiles_ini: "temperat",
        palettes: ["isotem", "temperat", "unittem"],
        archives: &["isotemmd", "isotemp", "temperat", "tem"],
        yuri_only: false,
    },
    TheaterKind {
        id: "SNOW",
        extension: "sno",
        letter: 'A',
        tiles_ini: "snow",
        palettes: ["isosno", "snow", "unitsno"],
        archives: &["isosnomd", "snowmd", "isosnow", "snow", "sno"],
        yuri_only: false,
    },
    TheaterKind {
        id: "URBAN",
        extension: "urb",
        letter: 'U',
        tiles_ini: "urban",
        palettes: ["isourb", "urban", "uniturb"],
        archives: &["isourbmd", "isourb", "urban", "urb"],
        yuri_only: false,
    },
    TheaterKind {
        id: "NEWURBAN",
        extension: "ubn",
        letter: 'N',
        tiles_ini: "urbann",
        palettes: ["isoubn", "urbann", "unitubn"],
        archives: &["isoubnmd", "isoubn", "urbann", "ubn"],
        yuri_only: true,
    },
    TheaterKind {
        id: "DESERT",
        extension: "des",
        letter: 'D',
        tiles_ini: "desert",
        palettes: ["isodes", "desert", "unitdes"],
        archives: &["isodesmd", "isodes", "desert", "des"],
        yuri_only: true,
    },
    TheaterKind {
        id: "LUNAR",
        extension: "lun",
        letter: 'L',
        tiles_ini: "lunar",
        palettes: ["isolun", "lunar", "unitlun"],
        archives: &["isolunmd", "isolun", "lunar", "lun"],
        yuri_only: true,
    },
];

/// The theater a map names, ignoring case and spaces around it.
pub fn theater_kind(id: &str) -> Option<&'static TheaterKind> {
    THEATERS
        .iter()
        .find(|kind| kind.id.eq_ignore_ascii_case(id.trim()))
}
