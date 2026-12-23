//! What is placed on a map: waypoints, trees and other terrain objects, buildings, vehicles
//! and infantry.

/// Cell numbers in object sections are `y * CELL_NUMBER_ROW + x`.
const CELL_NUMBER_ROW: i64 = 1000;

/// A terrain object (a tree, a sign) standing on a cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerrainObject {
    pub x: i16,
    pub y: i16,
    /// The object's type name, as the map writes it; its picture is the theater file of that name.
    pub name: String,
}

/// Reads `[Terrain]` entries `<cell>=<NAME>`, keeping those on a cell `has_cell` accepts.
/// Returns them sorted by `(y, x)` and the number of entries skipped.
pub(crate) fn terrain(
    section: Option<&ini::Section>,
    has_cell: impl Fn(i16, i16) -> bool,
) -> (Vec<TerrainObject>, usize) {
    let Some(section) = section else {
        return (Vec::new(), 0);
    };
    let mut objects = Vec::new();
    let mut skipped = 0;
    for (key, value) in section.entries() {
        let name = value.trim();
        match numbered_cell(key).filter(|&(x, y)| has_cell(x, y)) {
            Some((x, y)) if !name.is_empty() => objects.push(TerrainObject {
                x,
                y,
                name: name.to_string(),
            }),
            _ => skipped += 1,
        }
    }
    objects.sort_by_key(|object| (object.y, object.x));
    (objects, skipped)
}

/// The position `(x, y)` a cell number means.
fn numbered_cell(number: &str) -> Option<(i16, i16)> {
    let number = number.trim().parse::<i64>().ok().filter(|&n| n >= 0)?;
    let x = i16::try_from(number % CELL_NUMBER_ROW).ok()?;
    let y = i16::try_from(number / CELL_NUMBER_ROW).ok()?;
    Some((x, y))
}

/// The most players a map has room for.
const MAX_PLAYERS: u8 = 8;

/// A numbered place on a map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Waypoint {
    pub number: u16,
    pub x: i16,
    pub y: i16,
    /// The player who starts there, from 1 as the game's menu counts them.
    pub player: Option<u8>,
}

/// Reads `[Waypoints]` entries `<number>=<cell>`, keeping those on a cell `has_cell` accepts.
/// Returns them sorted by number and the number of entries skipped. `has_starts` is whether
/// players start at the first ones.
pub(crate) fn waypoints(
    section: Option<&ini::Section>,
    has_starts: bool,
    has_cell: impl Fn(i16, i16) -> bool,
) -> (Vec<Waypoint>, usize) {
    let Some(section) = section else {
        return (Vec::new(), 0);
    };
    let mut waypoints = Vec::new();
    let mut skipped = 0;
    for (key, value) in section.entries() {
        let number = key.trim().parse::<u16>().ok();
        let cell = numbered_cell(value).filter(|&(x, y)| has_cell(x, y));
        let (Some(number), Some((x, y))) = (number, cell) else {
            skipped += 1;
            continue;
        };
        let player = u8::try_from(number)
            .ok()
            .filter(|&number| has_starts && number < MAX_PLAYERS)
            .map(|number| number + 1);
        waypoints.push(Waypoint {
            number,
            x,
            y,
            player,
        });
    }
    waypoints.sort_by_key(|waypoint| waypoint.number);
    (waypoints, skipped)
}

/// Full health in `[Structures]`.
pub const FULL_HEALTH: u16 = 256;

/// A building placed on a map: `[Structures]` `<index>=OWNER,ID,HEALTH,X,Y,FACING,…`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Structure {
    /// The house that owns it, as the map writes it.
    pub owner: String,
    /// The unit type's id.
    pub id: String,
    /// 0 to [`FULL_HEALTH`].
    pub health: u16,
    /// The foundation's top cell.
    pub x: i16,
    pub y: i16,
    pub facing: u8,
}

/// A vehicle placed on a map: `[Units]` `<index>=OWNER,ID,HEALTH,X,Y,FACING,MISSION,…`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    /// The house that owns it, as the map writes it.
    pub owner: String,
    /// The unit type's id.
    pub id: String,
    /// 0 to [`FULL_HEALTH`].
    pub health: u16,
    /// Its cell.
    pub x: i16,
    pub y: i16,
    /// 0 is north (up-right on screen), turning clockwise; 256 to a full turn.
    pub facing: u8,
    /// What it starts doing (`Guard`, `Harvest`, …) as the map writes it; empty when the line
    /// has none.
    pub mission: String,
}

/// Reads `[Units]` like [`structures`]: the first six fields of each line and the mission
/// after them, units on cells `has_cell` accepts, sorted by `(y, x)`, with the number of lines
/// skipped.
pub(crate) fn units(
    section: Option<&ini::Section>,
    has_cell: impl Fn(i16, i16) -> bool,
) -> (Vec<Unit>, usize) {
    let Some(section) = section else {
        return (Vec::new(), 0);
    };
    let mut units = Vec::new();
    let mut skipped = 0;
    for (_, value) in section.entries() {
        match structure(value).filter(|s| has_cell(s.x, s.y)) {
            Some(s) => units.push(Unit {
                owner: s.owner,
                id: s.id,
                health: s.health,
                x: s.x,
                y: s.y,
                facing: s.facing,
                mission: value
                    .split(',')
                    .nth(MISSION_FIELD)
                    .map_or(String::new(), |mission| mission.trim().to_string()),
            }),
            None => skipped += 1,
        }
    }
    units.sort_by_key(|unit| (unit.y, unit.x));
    (units, skipped)
}

/// The position of the mission in a `[Units]` line.
const MISSION_FIELD: usize = 6;

/// The highest sub cell a soldier can stand in: 0 is the centre, 1–4 the top, right, left and
/// bottom of the cell.
pub const LAST_SUB_CELL: u8 = 4;

/// A soldier placed on a map:
/// `[Infantry]` `<index>=OWNER,ID,HEALTH,X,Y,SUB_CELL,MISSION,FACING,…`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Infantry {
    /// The house that owns it, as the map writes it.
    pub owner: String,
    /// The unit type's id.
    pub id: String,
    /// 0 to [`FULL_HEALTH`].
    pub health: u16,
    /// Its cell.
    pub x: i16,
    pub y: i16,
    /// Where in the cell it stands, 0 to [`LAST_SUB_CELL`].
    pub sub_cell: u8,
    /// 0 is north (up-right on screen), turning clockwise; 256 to a full turn.
    pub facing: u8,
}

/// Reads `[Infantry]`: soldiers on cells `has_cell` accepts, sorted by `(y, x, sub_cell)`, with
/// the number of lines skipped and of sub cells past [`LAST_SUB_CELL`] read as the centre.
pub(crate) fn infantry(
    section: Option<&ini::Section>,
    has_cell: impl Fn(i16, i16) -> bool,
) -> (Vec<Infantry>, usize, usize) {
    let Some(section) = section else {
        return (Vec::new(), 0, 0);
    };
    let (mut soldiers, mut skipped, mut reset) = (Vec::new(), 0, 0);
    for (_, value) in section.entries() {
        match soldier(value).filter(|(s, _)| has_cell(s.x, s.y)) {
            Some((soldier, was_reset)) => {
                reset += usize::from(was_reset);
                soldiers.push(soldier);
            }
            None => skipped += 1,
        }
    }
    soldiers.sort_by_key(|s| (s.y, s.x, s.sub_cell));
    (soldiers, skipped, reset)
}

/// A soldier's line, and whether its sub cell was past the last and read as the centre.
fn soldier(value: &str) -> Option<(Infantry, bool)> {
    let fields: Vec<&str> = value.split(',').map(str::trim).collect();
    let [owner, id, health, x, y, sub_cell, _mission, facing, ..] = fields[..] else {
        return None;
    };
    let health = health.parse::<u16>().ok().filter(|&h| h <= FULL_HEALTH)?;
    if owner.is_empty() || id.is_empty() {
        return None;
    }
    let sub_cell: u8 = sub_cell.parse().ok()?;
    let was_reset = sub_cell > LAST_SUB_CELL;
    Some((
        Infantry {
            owner: owner.to_string(),
            id: id.to_string(),
            health,
            x: x.parse().ok()?,
            y: y.parse().ok()?,
            sub_cell: if was_reset { 0 } else { sub_cell },
            facing: facing.parse().ok()?,
        },
        was_reset,
    ))
}

/// Reads `[Structures]`, keeping buildings whose top cell `has_cell` accepts; the fields after
/// the facing are ignored. Returns them sorted by `(y, x)` and the number of lines skipped.
pub(crate) fn structures(
    section: Option<&ini::Section>,
    has_cell: impl Fn(i16, i16) -> bool,
) -> (Vec<Structure>, usize) {
    let Some(section) = section else {
        return (Vec::new(), 0);
    };
    let mut structures = Vec::new();
    let mut skipped = 0;
    for (_, value) in section.entries() {
        match structure(value).filter(|s| has_cell(s.x, s.y)) {
            Some(structure) => structures.push(structure),
            None => skipped += 1,
        }
    }
    structures.sort_by_key(|structure| (structure.y, structure.x));
    (structures, skipped)
}

fn structure(value: &str) -> Option<Structure> {
    let fields: Vec<&str> = value.split(',').map(str::trim).collect();
    let [owner, id, health, x, y, facing, ..] = fields[..] else {
        return None;
    };
    let health = health.parse::<u16>().ok().filter(|&h| h <= FULL_HEALTH)?;
    if owner.is_empty() || id.is_empty() {
        return None;
    }
    Some(Structure {
        owner: owner.to_string(),
        id: id.to_string(),
        health,
        x: x.parse().ok()?,
        y: y.parse().ok()?,
        facing: facing.parse().ok()?,
    })
}
