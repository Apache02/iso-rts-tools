//! Tile sets of a theater and the colours cells are drawn with.

/// Colour of a cell whose tile set is unknown.
pub const FALLBACK_COLOUR: [u8; 3] = [110, 110, 110];
/// How much brighter each height level makes a cell, per channel.
pub const LEVEL_SHADE: u8 = 8;

struct TileSet {
    tiles: u32,
    file_name: Option<String>,
    set_name: Option<String>,
    colour: Option<[u8; 3]>,
}

/// A trimmed, non-empty text value of a section.
fn text(section: &ini::Section, key: &str) -> Option<String> {
    section
        .get(key)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// The keys of `[General]` that name the bridge tile sets by number.
const BRIDGE_SET_KEYS: [&str; 3] = ["BridgeSet", "TrainBridgeSet", "WoodBridgeSet"];

/// The tile sets of a theater tiles INI, in number order.
pub struct TileSets {
    sets: Vec<TileSet>,
    /// The sets `[General]` names as bridges.
    bridge_sets: Vec<usize>,
}

impl TileSets {
    /// Reads `[TileSet0000]`, `[TileSet0001]`, … until the first missing number.
    ///
    /// A `TilesInSet` that is not a number counts as 0, as in the game.
    pub fn parse(bytes: &[u8]) -> TileSets {
        let ini = ini::Ini::parse(bytes);
        let mut sets = Vec::new();
        while let Some(section) = ini.section(&format!("TileSet{:04}", sets.len())) {
            sets.push(TileSet {
                tiles: section
                    .get("TilesInSet")
                    .and_then(|v| v.trim().parse().ok())
                    .unwrap_or(0),
                file_name: text(section, "FileName"),
                set_name: text(section, "SetName"),
                colour: section.get("LowRadarColor").and_then(parse_colour),
            });
        }
        let bridge_sets = ini
            .section("General")
            .map(|general| {
                BRIDGE_SET_KEYS
                    .iter()
                    .filter_map(|key| general.get(key))
                    // A value may carry a trailing comment: `WoodBridgeSet = 158 ;101`.
                    .filter_map(|value| value.split(';').next()?.trim().parse().ok())
                    .collect()
            })
            .unwrap_or_default();
        TileSets { sets, bridge_sets }
    }

    /// Whether a tile number belongs to a bridge set (`BridgeSet`, `TrainBridgeSet`,
    /// `WoodBridgeSet` in `[General]`).
    pub fn is_bridge(&self, tile: u16) -> bool {
        self.locate(tile)
            .is_some_and(|(set, _)| self.bridge_sets.contains(&set))
    }

    /// The number of tile sets.
    pub fn len(&self) -> usize {
        self.sets.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sets.is_empty()
    }

    /// The base file name of a set's tile files, without number or extension.
    pub fn file_name(&self, set: usize) -> Option<&str> {
        self.sets.get(set)?.file_name.as_deref()
    }

    /// A set's descriptive name (`SetName`), as editors show it.
    pub fn set_name(&self, set: usize) -> Option<&str> {
        self.sets.get(set)?.set_name.as_deref()
    }

    /// How many tiles a set has; 0 for a set that does not exist.
    pub fn tiles_in_set(&self, set: usize) -> u32 {
        self.sets.get(set).map_or(0, |set| set.tiles)
    }

    /// The set that owns a tile number and the tile's 0-based index in it: tile numbers count
    /// through the sets in order.
    pub fn locate(&self, tile: u16) -> Option<(usize, u32)> {
        let mut first = 0u32;
        for (index, set) in self.sets.iter().enumerate() {
            let end = first.saturating_add(set.tiles);
            if u32::from(tile) < end {
                return Some((index, u32::from(tile) - first));
            }
            first = end;
        }
        None
    }

    /// The low radar colour of the set that owns this tile index.
    pub fn colour(&self, tile: u16) -> Option<[u8; 3]> {
        let (set, _) = self.locate(tile)?;
        self.sets[set].colour
    }
}

fn parse_colour(value: &str) -> Option<[u8; 3]> {
    let parts: Vec<u8> = value
        .split(',')
        .map(|part| part.trim().parse().ok())
        .collect::<Option<_>>()?;
    parts.try_into().ok()
}

/// The colour a cell is drawn with: its tile set's colour, brightened by height.
pub fn cell_colour(sets: Option<&TileSets>, cell: &crate::IsoCell) -> [u8; 3] {
    let base = sets
        .and_then(|sets| sets.colour(cell.tile))
        .unwrap_or(FALLBACK_COLOUR);
    let shade = LEVEL_SHADE.saturating_mul(cell.level);
    base.map(|channel| channel.saturating_add(shade))
}
