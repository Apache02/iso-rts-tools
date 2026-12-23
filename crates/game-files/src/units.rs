//! The types of buildings, vehicles, aircraft and infantry: what the rules and art INI files say
//! about how they look.

use ini::Section;
use shp::Shp;

use crate::game::Files;
use crate::theater::PaletteKind;
use crate::theaters::TheaterKind;
use crate::types::{GENERIC_LETTER, Types, read_picture, with_second_letter};

/// Beginnings of the names, in lower case, whose pictures the game takes for `NewTheater=yes`
/// ones whatever their art says.
const THEATER_PREFIXES: [&str; 8] = ["ca", "ct", "ga", "gt", "na", "nt", "ya", "yt"];
/// Art keys of the animations a standing building shows, by their beginning.
const LAMPS: [&str; 4] = [
    "ActiveAnim",
    "ActiveAnimTwo",
    "ActiveAnimThree",
    "ActiveAnimFour",
];
const OTHER_LAYERS: [&str; 3] = ["IdleAnim", "IdleAnimTwo", "SuperAnim"];
/// Map facings to one of the eight facings of a picture.
const FACING_STEP: u8 = 32;
/// The parts of a colour in `[Colors]` run from 0 to this.
const COLOUR_MAX: f32 = 255.0;

/// A picture by the names of its file, the first the game has.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Picture(Vec<String>);

impl Picture {
    /// The file names, lower case, in the order they are looked for.
    pub fn names(&self) -> &[String] {
        &self.0
    }

    /// The picture; `None` when the game has no such file. The error names the file.
    pub fn read(&self, files: &Files) -> Result<Option<Shp>, String> {
        read_picture(files, &self.0)
    }
}

/// One frame of an animation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Still {
    pub picture: Picture,
    pub frame: usize,
    /// Whether the second half of the frames are shadows.
    pub shadow: bool,
}

/// An animation drawn with a building.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layer {
    pub whole: Still,
    /// What it shows on a damaged building, when that differs.
    pub damaged: Option<Still>,
    /// Pixels from the building's anchor.
    pub offset: [i32; 2],
    /// Whether it is in front of the body.
    pub above: bool,
}

/// A voxel model that turns on another; the file names have no extension.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Turret {
    pub model: String,
    /// Its barrel, which the game may lack.
    pub barrel: String,
    /// On a building: pixels from its anchor. On a vehicle: leptons forward, and 0.
    pub offset: [i32; 2],
}

/// How a building looks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Building {
    /// The game does not show it (a lamp).
    pub invisible: bool,
    /// Cells taken, width and height.
    pub foundation: [u8; 2],
    pub palette: PaletteKind,
    /// Whether it takes its owner's colour.
    pub remapable: bool,
    /// Its frame follows the walls beside it.
    pub wall: bool,
    pub body: Picture,
    /// The plate under it.
    pub bib: Option<Picture>,
    pub layers: Vec<Layer>,
    pub turret: Option<Turret>,
}

/// How a vehicle or an aircraft looks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Look {
    Model(Model),
    Picture(Standing),
}

/// A vehicle drawn from voxel models; the file name has no extension.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Model {
    pub body: String,
    pub turret: Option<Turret>,
    /// Whether it leans on ramps.
    pub tilts: bool,
}

/// A picture with frames for eight facings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing {
    pub picture: Picture,
    /// Whether it takes its owner's colour.
    pub remapable: bool,
    /// The frame that faces up on the screen.
    first: usize,
    /// Frames from one facing to the next, counter-clockwise.
    step: usize,
}

impl Standing {
    /// The frame for a map facing: 0 is north, up and to the right on the screen, and facings
    /// turn clockwise, 256 to a full turn.
    pub fn frame(&self, facing: u8) -> usize {
        self.first + usize::from((u8::MAX - facing) / FACING_STEP) * self.step
    }
}

impl Types {
    /// A building type; `None` when the rules have none of this name.
    pub fn building(&self, theater: &TheaterKind, id: &str) -> Option<Building> {
        self.rules.get(id)?;
        let art = self.picture(id);
        let terrain_palette = self.art.is_yes(art, "TerrainPalette");
        let foundation = self
            .art
            .value(art, "Foundation")
            .and_then(parse_foundation)
            .unwrap_or([1, 1]);
        // The lamps of a refinery tell how full it is: the first is that of an empty one.
        let lamps = if self.rules.is_yes(id, "Refinery") {
            &LAMPS[..1]
        } else {
            &LAMPS[..]
        };
        let layers = lamps
            .iter()
            .chain(&OTHER_LAYERS)
            .filter_map(|key| self.layer(theater, art, key))
            .collect();
        Some(Building {
            invisible: self.rules.is_yes(id, "InvisibleInGame"),
            foundation,
            palette: if terrain_palette {
                PaletteKind::Tiles
            } else {
                PaletteKind::Units
            },
            remapable: !terrain_palette,
            wall: self.rules.is_yes(id, "Wall"),
            body: self.building_picture(theater, art, self.art.value(art, "Image").unwrap_or(art)),
            bib: self
                .art
                .value(art, "BibShape")
                .map(|bib| self.building_picture(theater, bib, bib)),
            layers,
            turret: self.building_turret(id, art),
        })
    }

    /// The file `name` of a building or its animation, as the art section `section` says.
    fn building_picture(&self, theater: &TheaterKind, section: &str, name: &str) -> Picture {
        let name = name.to_lowercase();
        if self.art.is_yes(section, "Theater") {
            return Picture(vec![format!("{name}.{}", theater.extension)]);
        }
        let plain = format!("{name}.shp");
        let is_known = THEATER_PREFIXES.iter().any(|start| name.starts_with(start));
        if is_known || self.art.is_yes(section, "NewTheater") {
            let [own, generic] = [theater.letter, GENERIC_LETTER]
                .map(|letter| with_second_letter(&plain, letter.to_ascii_lowercase()));
            return Picture(vec![own, generic, plain]);
        }
        Picture(vec![plain])
    }

    /// The animation the art section `art` names with `key`.
    fn layer(&self, theater: &TheaterKind, art: &str, key: &str) -> Option<Layer> {
        let number = |suffix: &str| self.art.number(art, &format!("{key}{suffix}")).unwrap_or(0);
        let still = |name: &str| Still {
            picture: self.building_picture(
                theater,
                name,
                self.art.value(name, "Image").unwrap_or(name),
            ),
            frame: ["LoopStart", "Start"]
                .iter()
                .find_map(|key| self.art.number(name, key))
                .and_then(|frame| usize::try_from(frame).ok())
                .unwrap_or(0),
            shadow: self.art.is_yes(name, "Shadow"),
        };
        Some(Layer {
            whole: still(self.art.value(art, key)?),
            damaged: self.art.value(art, &format!("{key}Damaged")).map(still),
            offset: [number("X"), number("Y")],
            above: number("YSort").saturating_sub(number("ZAdjust")) >= 0,
        })
    }

    fn building_turret(&self, id: &str, art: &str) -> Option<Turret> {
        if !self.rules.is_yes(id, "Turret") || !self.rules.is_yes(id, "TurretAnimIsVoxel") {
            return None;
        }
        let model = match self.rules.value(id, "TurretAnim") {
            Some(model) => model.to_lowercase(),
            None => format!("{}tur", art.to_lowercase()),
        };
        let offset =
            ["TurretAnimX", "TurretAnimY"].map(|key| self.rules.number(id, key).unwrap_or(0));
        Some(Turret {
            barrel: format!("{model}barl"),
            model,
            offset,
        })
    }

    /// A vehicle or aircraft type; `None` when the rules have none of this name.
    pub fn vehicle(&self, id: &str) -> Option<Look> {
        self.rules.get(id)?;
        let art = self.picture(id);
        let name = art.to_lowercase();
        if !self.art.is_yes(art, "Voxel") {
            let frames = self.art.number(art, "WalkFrames").unwrap_or(1);
            return Some(Look::Picture(Standing {
                picture: Picture(vec![format!("{name}.shp")]),
                remapable: true,
                first: 0,
                step: usize::try_from(frames).unwrap_or(1),
            }));
        }
        let turret = self.rules.is_yes(id, "Turret").then(|| Turret {
            model: format!("{name}tur"),
            barrel: format!("{name}barl"),
            offset: [self.art.number(art, "TurretOffset").unwrap_or(0), 0],
        });
        Some(Look::Model(Model {
            body: name,
            turret,
            tilts: self.rules.value(id, "IsTilter").is_none() || self.rules.is_yes(id, "IsTilter"),
        }))
    }

    /// An infantry type; `None` when the rules have none of this name.
    pub fn soldier(&self, id: &str) -> Option<Standing> {
        self.rules.get(id)?;
        let art = self.picture(id);
        // `Ready=<first frame>,<frames>,<frames to the next facing>`.
        let [first, step] = self
            .art
            .value(art, "Sequence")
            .and_then(|sequence| self.art.value(sequence, "Ready"))
            .and_then(|ready| {
                let mut parts = ready.split(',').map(|part| part.trim().parse().ok());
                Some([parts.next()??, parts.nth(1)??])
            })
            .unwrap_or([0, 0]);
        Some(Standing {
            picture: Picture(vec![format!("{}.shp", art.to_lowercase())]),
            remapable: self.art.is_yes(art, "Remapable"),
            first,
            step,
        })
    }

    /// Whether the radar shows things of a type; not those the rules do not have.
    pub fn is_on_radar(&self, id: &str) -> bool {
        self.rules.get(id).is_some()
            && !self.rules.is_yes(id, "RadarInvisible")
            && !self.rules.is_yes(id, "InvisibleInGame")
    }

    /// The colour an overlay or terrain object has on the radar, if it shows there.
    pub fn radar_colour(&self, id: &str) -> Option<[u8; 3]> {
        if !self.is_on_radar(id) {
            return None;
        }
        parse_bytes(self.rules.value(id, "RadarColor")?)
    }

    /// The colour of a house, as red, green and blue.
    pub fn house_colour(&self, house: &str) -> Option<[u8; 3]> {
        let name = self.rules.value(house, "Color")?;
        let colour = self
            .rules
            .get("Colors")
            .into_iter()
            .flat_map(Section::entries)
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, colour)| colour)?;
        Some(rgb(parse_bytes(colour)?))
    }
}

/// The first three numbers of a list.
fn parse_bytes(list: &str) -> Option<[u8; 3]> {
    let mut parts = list.split(',').map(|part| part.trim().parse().ok());
    Some([parts.next()??, parts.next()??, parts.next()??])
}

/// `<width>x<height>`; `None` for `Custom` and the like.
fn parse_foundation(value: &str) -> Option<[u8; 2]> {
    let (width, height) = value.split_once(['x', 'X'])?;
    Some([width.trim().parse().ok()?, height.trim().parse().ok()?])
}

/// The colour of a hue, saturation and value, all from 0 to 255.
fn rgb(hsv: [u8; 3]) -> [u8; 3] {
    let [hue, saturation, value] = hsv.map(|part| f32::from(part) / COLOUR_MAX);
    // Each channel is full for a third of the turn around its own hue and falls off beside it.
    [0.0, 2.0 / 3.0, 1.0 / 3.0].map(|shift| {
        let distance = ((hue + shift).fract() * 6.0 - 3.0).abs();
        let pure = (distance - 1.0).clamp(0.0, 1.0);
        (value * (1.0 - saturation * (1.0 - pure)) * COLOUR_MAX).round() as u8
    })
}
