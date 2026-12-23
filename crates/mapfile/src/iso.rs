//! The `[Map]` section and the terrain packed in `[IsoMapPack5]`.

use std::collections::BTreeMap;
use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use crate::lzo;
use crate::objects::{self, Infantry, Structure, TerrainObject, Unit, Waypoint};
use crate::overlays::{self, Overlay};

const MAP_SECTION: &str = "Map";
const BASIC_SECTION: &str = "Basic";
const WAYPOINTS_SECTION: &str = "Waypoints";
const TERRAIN_SECTION: &str = "Terrain";
const STRUCTURES_SECTION: &str = "Structures";
const UNITS_SECTION: &str = "Units";
const AIRCRAFT_SECTION: &str = "Aircraft";
const INFANTRY_SECTION: &str = "Infantry";
const PACK_SECTION: &str = "IsoMapPack5";
/// Size of one cell record in the decompressed terrain.
pub(crate) const RECORD_SIZE: usize = 11;
/// Size of a block header: compressed and decompressed sizes.
pub(crate) const BLOCK_HEADER_SIZE: usize = 4;
/// Tile number that stands for tile 0, clear ground.
const CLEAR_TILE: i32 = 0xFFFF;
/// The largest map width or height accepted, in cells.
pub const MAX_MAP_SIDE: i32 = 512;

/// One terrain cell of a map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IsoCell {
    pub x: i16,
    pub y: i16,
    pub tile: u16,
    pub subtile: u8,
    pub level: u8,
}

/// The terrain of a map file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapFile {
    /// `[Map] Size`: left, top, width, height.
    pub size: [i32; 4],
    /// `[Map] LocalSize`: the playable part of `size`.
    pub local_size: [i32; 4],
    pub theater: String,
    /// Cells sorted by `(y, x)`, one per position.
    pub cells: Vec<IsoCell>,
    /// `[Waypoints]`: numbered places, sorted by number. Players start at the first ones, unless
    /// it is a campaign map, whose scripts use them.
    pub waypoints: Vec<Waypoint>,
    /// `[Waypoints]` entries that were not read: bad number, bad cell number, cell off the map.
    pub skipped_waypoints: usize,
    /// `[Terrain]`: trees and other terrain objects, sorted by `(y, x)`.
    pub terrain_objects: Vec<TerrainObject>,
    /// `[Terrain]` entries that were not read: bad cell number, cell off the map, no name.
    pub skipped_terrain: usize,
    /// `[OverlayPack]`: the overlays on map cells, sorted by `(y, x)`.
    pub overlays: Vec<Overlay>,
    /// Overlays set on grid positions that are not map cells.
    pub skipped_overlays: usize,
    /// Why the overlay packs could not be read; the map then has no overlays.
    pub overlay_error: Option<String>,
    /// `[Structures]`: buildings by their top cell, sorted by `(y, x)`.
    pub structures: Vec<Structure>,
    /// `[Structures]` lines that were not read: malformed, or top cell off the map.
    pub skipped_structures: usize,
    /// `[Units]`: vehicles by their cell, sorted by `(y, x)`.
    pub units: Vec<Unit>,
    /// `[Units]` lines that were not read: malformed, or cell off the map.
    pub skipped_units: usize,
    /// `[Aircraft]`: read and sorted as `units`.
    pub aircraft: Vec<Unit>,
    /// `[Aircraft]` lines that were not read: malformed, or cell off the map.
    pub skipped_aircraft: usize,
    /// `[Infantry]`: soldiers by their cell and sub cell, sorted by `(y, x, sub_cell)`.
    pub infantry: Vec<Infantry>,
    /// `[Infantry]` lines that were not read: malformed, or cell off the map.
    pub skipped_infantry: usize,
    /// `[Infantry]` sub cells past the last one, read as the centre.
    pub reset_sub_cells: usize,
}

/// Why a map could not be read: the section, an offset and a message.
///
/// For `IsoMapPack5` the offset is in the decoded bytes; otherwise it is 0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapError {
    pub section: &'static str,
    pub offset: usize,
    pub message: String,
}

impl MapError {
    fn new(section: &'static str, offset: usize, message: impl Into<String>) -> MapError {
        MapError {
            section,
            offset,
            message: message.into(),
        }
    }
}

impl fmt::Display for MapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}] at offset {}: {}",
            self.section, self.offset, self.message
        )
    }
}

impl std::error::Error for MapError {}

impl MapFile {
    /// Reads `[Map]` and `[IsoMapPack5]` from map file bytes.
    pub fn parse(bytes: &[u8]) -> Result<MapFile, MapError> {
        let ini = ini::Ini::parse(bytes);
        let map = ini
            .section(MAP_SECTION)
            .ok_or_else(|| MapError::new(MAP_SECTION, 0, "section is missing"))?;
        let size = rect(map.get("Size"), "Size")?;
        if !(1..=MAX_MAP_SIDE).contains(&size[2]) || !(1..=MAX_MAP_SIDE).contains(&size[3]) {
            return Err(MapError::new(
                MAP_SECTION,
                0,
                format!("Size width and height must be 1 to {MAX_MAP_SIDE}"),
            ));
        }
        let local_size = rect(map.get("LocalSize"), "LocalSize")?;
        let theater = map
            .get("Theater")
            .ok_or_else(|| MapError::new(MAP_SECTION, 0, "Theater is missing"))?
            .to_string();
        let pack = ini
            .section(PACK_SECTION)
            .ok_or_else(|| MapError::new(PACK_SECTION, 0, "section is missing"))?;
        let raw = unpack(pack)?;
        let mut map = MapFile {
            size,
            local_size,
            theater,
            cells: cells(&raw, [size[2], size[3]]),
            waypoints: Vec::new(),
            skipped_waypoints: 0,
            terrain_objects: Vec::new(),
            skipped_terrain: 0,
            overlays: Vec::new(),
            skipped_overlays: 0,
            overlay_error: None,
            structures: Vec::new(),
            skipped_structures: 0,
            units: Vec::new(),
            skipped_units: 0,
            aircraft: Vec::new(),
            skipped_aircraft: 0,
            infantry: Vec::new(),
            skipped_infantry: 0,
            reset_sub_cells: 0,
        };
        let is_campaign = ini
            .section(BASIC_SECTION)
            .and_then(|basic| basic.get("MultiplayerOnly"))
            .is_some_and(|value| {
                ["0", "no", "false"]
                    .iter()
                    .any(|no| value.trim().eq_ignore_ascii_case(no))
            });
        let section = ini.section(WAYPOINTS_SECTION);
        let (waypoints, skipped) =
            objects::waypoints(section, !is_campaign, |x, y| map.cell(x, y).is_some());
        map.waypoints = waypoints;
        map.skipped_waypoints = skipped;
        let (objects, skipped) = objects::terrain(ini.section(TERRAIN_SECTION), |x, y| {
            map.cell(x, y).is_some()
        });
        map.terrain_objects = objects;
        map.skipped_terrain = skipped;
        let (overlays, skipped, error) = overlays::read(&ini, |x, y| map.cell(x, y).is_some());
        map.overlays = overlays;
        map.skipped_overlays = skipped;
        map.overlay_error = error;
        let (structures, skipped) = objects::structures(ini.section(STRUCTURES_SECTION), |x, y| {
            map.cell(x, y).is_some()
        });
        map.structures = structures;
        map.skipped_structures = skipped;
        let (units, skipped) =
            objects::units(ini.section(UNITS_SECTION), |x, y| map.cell(x, y).is_some());
        map.units = units;
        map.skipped_units = skipped;
        let (aircraft, skipped) = objects::units(ini.section(AIRCRAFT_SECTION), |x, y| {
            map.cell(x, y).is_some()
        });
        map.aircraft = aircraft;
        map.skipped_aircraft = skipped;
        let (infantry, skipped, reset) =
            objects::infantry(ini.section(INFANTRY_SECTION), |x, y| {
                map.cell(x, y).is_some()
            });
        map.infantry = infantry;
        map.skipped_infantry = skipped;
        map.reset_sub_cells = reset;
        Ok(map)
    }

    /// The overlay on the cell at `x`, `y`, if there is one.
    pub fn overlay(&self, x: i16, y: i16) -> Option<&Overlay> {
        self.overlays
            .binary_search_by_key(&(y, x), |overlay| (overlay.y, overlay.x))
            .ok()
            .map(|index| &self.overlays[index])
    }

    /// The cell at `x`, `y`, if the map has one there.
    pub fn cell(&self, x: i16, y: i16) -> Option<&IsoCell> {
        self.cells
            .binary_search_by_key(&(y, x), |cell| (cell.y, cell.x))
            .ok()
            .map(|index| &self.cells[index])
    }

    /// The first and last rect columns and rows of `LocalSize`, inclusive. A cell `(x, y)` lies
    /// in rect column `x - y + width - 1` and row `x + y - width - 1`, in half-cell steps.
    fn local_range(&self) -> [[i32; 2]; 2] {
        let [left, top, width, height] = self.local_size;
        let first = [left.saturating_mul(2), top.saturating_mul(2)];
        let last = [
            left.saturating_add(width)
                .saturating_mul(2)
                .saturating_sub(1),
            top.saturating_add(height)
                .saturating_mul(2)
                .saturating_sub(1),
        ];
        [first, last]
    }

    /// The top-left and bottom-right ground cells `[x, y]` of the playable area, `LocalSize`.
    pub fn local_corners(&self) -> [[i32; 2]; 2] {
        let width = self.size[2];
        self.local_range().map(|[column, row]| {
            // The inverse of the rect column and row at ground level.
            let x = (column.saturating_add(row) / 2).saturating_add(1);
            [
                x,
                x.saturating_sub(column)
                    .saturating_add(width)
                    .saturating_sub(1),
            ]
        })
    }
}

fn rect(value: Option<&str>, key: &str) -> Result<[i32; 4], MapError> {
    let bad = || MapError::new(MAP_SECTION, 0, format!("{key} is not four integers"));
    let value = value.ok_or_else(|| MapError::new(MAP_SECTION, 0, format!("{key} is missing")))?;
    let numbers: Vec<i32> = value
        .split(',')
        .map(|part| part.trim().parse().map_err(|_| bad()))
        .collect::<Result<_, _>>()?;
    numbers.try_into().map_err(|_| bad())
}

fn unpack(pack: &ini::Section) -> Result<Vec<u8>, MapError> {
    unpack_blocks(pack, PACK_SECTION, |block, raw_len| {
        lzo::decompress(block, raw_len).map_err(|e| (e.offset, e.to_string()))
    })
}

/// Joins a pack section's values in key order, decodes base64, then decompresses each block
/// (`u16` packed size, `u16` raw size, data) with `decompress`, which returns an input offset
/// and a message on failure.
pub(crate) fn unpack_blocks(
    pack: &ini::Section,
    section: &'static str,
    decompress: impl Fn(&[u8], usize) -> Result<Vec<u8>, (usize, String)>,
) -> Result<Vec<u8>, MapError> {
    let mut lines = Vec::new();
    for (key, value) in pack.entries() {
        let number: u32 = key
            .parse()
            .map_err(|_| MapError::new(section, 0, format!("key {key:?} is not a number")))?;
        lines.push((number, value));
    }
    lines.sort_by_key(|&(number, _)| number);
    let text: String = lines.iter().map(|&(_, value)| value).collect();
    let packed = STANDARD
        .decode(text.as_bytes())
        .map_err(|e| MapError::new(section, 0, format!("bad base64: {e}")))?;

    let mut raw = Vec::new();
    let mut offset = 0;
    while offset < packed.len() {
        let header = packed
            .get(offset..offset + BLOCK_HEADER_SIZE)
            .ok_or_else(|| MapError::new(section, offset, "block header is cut short"))?;
        let packed_len = u16::from_le_bytes([header[0], header[1]]) as usize;
        let raw_len = u16::from_le_bytes([header[2], header[3]]) as usize;
        let start = offset + BLOCK_HEADER_SIZE;
        let block = packed
            .get(start..start + packed_len)
            .ok_or_else(|| MapError::new(section, start, "block data is cut short"))?;
        let data = decompress(block, raw_len)
            .map_err(|(at, message)| MapError::new(section, start + at, message))?;
        raw.extend_from_slice(&data);
        offset = start + packed_len;
    }
    Ok(raw)
}

/// Every cell position of a map `size` cells wide and high: rows of the map rectangle hold
/// `width` and `width - 1` cells in turn, `2 * height` rows in all.
fn grid(size: [i32; 2]) -> impl Iterator<Item = (i16, i16)> {
    let [width, height] = size;
    (0..2 * height).flat_map(move |row| {
        (row % 2..2 * width - 1).step_by(2).map(move |column| {
            // The inverse of the rect position: column = x - y + width - 1, row = x + y - width - 1.
            let x = (column + row) / 2 + 1;
            let y = x - column + width - 1;
            (x as i16, y as i16)
        })
    })
}

/// Splits decompressed bytes into cells and fills the rest of the map's grid with clear ground.
///
/// A later record for a position replaces an earlier one. Bytes after the last whole record are
/// padding and are ignored, as the game does.
fn cells(raw: &[u8], size: [i32; 2]) -> Vec<IsoCell> {
    let mut by_position: BTreeMap<(i16, i16), IsoCell> = grid(size)
        .map(|(x, y)| {
            let clear = IsoCell {
                x,
                y,
                tile: 0,
                subtile: 0,
                level: 0,
            };
            ((y, x), clear)
        })
        .collect();
    for record in raw.as_chunks::<RECORD_SIZE>().0 {
        let x = i16::from_le_bytes([record[0], record[1]]);
        let y = i16::from_le_bytes([record[2], record[3]]);
        let tile = i32::from_le_bytes([record[4], record[5], record[6], record[7]]);
        // Editors write -1 or 0xFFFF for clear ground; anything else outside u16 is treated the same.
        let tile = match u16::try_from(tile) {
            Ok(tile) if i32::from(tile) != CLEAR_TILE => tile,
            _ => 0,
        };
        let cell = IsoCell {
            x,
            y,
            tile,
            subtile: record[8],
            level: record[9],
        };
        by_position.insert((y, x), cell);
    }
    by_position.into_values().collect()
}
