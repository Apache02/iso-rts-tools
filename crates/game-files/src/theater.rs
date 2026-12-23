//! The ground graphics of one theater: its tile catalogue, tile files and palettes.

use mapfile::TileSets;
use palette::Palette;

use crate::game::{Files, GameError};
use crate::theaters::TheaterKind;

/// Letters of a tile's alternative pictures, after its number.
const VARIANT_LETTERS: std::ops::RangeInclusive<char> = 'a'..='g';
/// Multipliers of the position hash that picks a variant.
const HASH_X: u32 = 73_856_093;
const HASH_Y: u32 = 19_349_663;
/// Maps store tile numbers in 16 bits; the catalogue is read no further.
const TILE_NUMBERS: usize = u16::MAX as usize + 1;

/// MurmurHash3's 32-bit finaliser (Austin Appleby, public domain): mixes every input bit into
/// the low bits, so a choice by `% count` shows no pattern.
fn mix_bits(mut hash: u32) -> u32 {
    hash ^= hash >> 16;
    hash = hash.wrapping_mul(0x85eb_ca6b);
    hash ^= hash >> 13;
    hash = hash.wrapping_mul(0xc2b2_ae35);
    hash ^ (hash >> 16)
}

/// A theater's palettes, by their place in [`Theater::palettes`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PaletteKind {
    /// Tiles, and most objects that stand on them.
    Tiles = 0,
    Objects = 1,
    Units = 2,
}

/// The pictures of one tile number with their file names: the plain file first, then `a` to `g`.
#[derive(Default)]
struct Tile {
    templates: Vec<tmp::Template>,
    files: Vec<String>,
}

/// A loaded theater.
pub struct Theater {
    pub kind: &'static TheaterKind,
    pub sets: TileSets,
    /// Indexed by [`PaletteKind`].
    pub palettes: [Palette; 3],
    /// One line per tile file that could not be read: `<file>: <error>`.
    pub broken: Vec<String>,
    tiles: Vec<Tile>,
}

impl Theater {
    /// Reads the catalogue, every tile file and the palettes. A tile file that cannot be read is
    /// listed in `broken`, one with another cell size is skipped.
    pub fn load(files: &Files) -> Result<Theater, GameError> {
        let kind = files.theater();
        let read = |name: &str| files.read(name).ok_or_else(|| files.missing(name));
        let suffix = if files.has_yuri() { "md" } else { "" };
        let sets = TileSets::parse(&read(&format!("{}{suffix}.ini", kind.tiles_ini))?);
        let mut palettes = [[[0; 3]; 256]; 3];
        for (palette, name) in palettes.iter_mut().zip(kind.palettes) {
            let name = format!("{name}.pal");
            *palette =
                palette::parse_pal(&read(&name)?).map_err(|e| GameError(format!("{name}: {e}")))?;
        }
        let (tiles, broken) = read_tiles(files, &sets);
        Ok(Theater {
            kind,
            sets,
            palettes,
            broken,
            tiles,
        })
    }

    /// How many tile numbers the catalogue has.
    pub fn tile_count(&self) -> usize {
        self.tiles.len()
    }

    /// The plain file a tile number belongs to, whether or not the game has it; `None` past the
    /// catalogue and for a set without files.
    pub fn catalogue_file(&self, tile: u16) -> Option<String> {
        let (set, index) = self.sets.locate(tile)?;
        let name = self.sets.file_name(set)?.to_lowercase();
        Some(tile_file_name(&name, index + 1, "", self.kind.extension))
    }

    /// The pictures of a tile number; empty when it has none.
    pub fn variants(&self, tile: u16) -> &[tmp::Template] {
        self.tiles
            .get(usize::from(tile))
            .map_or(&[], |tile| tile.templates.as_slice())
    }

    /// Which variant a cell at `x`, `y` shows: the game picks at random, this by position, so
    /// that a map looks the same every time. Bridge tiles always show the first: their other
    /// variants are damaged pictures. The rule follows WorldAlteringEditor (CnCNet, GPL-3.0),
    /// `MapView.DrawTerrainTile`.
    pub fn variant_for(&self, tile: u16, x: i16, y: i16) -> Option<usize> {
        let count = self.variants(tile).len();
        if count == 0 {
            return None;
        }
        if self.sets.is_bridge(tile) {
            return Some(0);
        }
        let hash =
            (i32::from(x) as u32).wrapping_mul(HASH_X) ^ (i32::from(y) as u32).wrapping_mul(HASH_Y);
        Some(mix_bits(hash) as usize % count)
    }

    /// The file a map cell at `x`, `y` with this tile number takes its picture from.
    pub fn tile_file(&self, tile: u16, x: i16, y: i16) -> Option<&str> {
        let variant = self.variant_for(tile, x, y)?;
        Some(self.tiles[usize::from(tile)].files[variant].as_str())
    }
}

/// The file of a set's tile, counted from 1.
fn tile_file_name(set: &str, number: u32, variant: &str, extension: &str) -> String {
    format!("{set}{number:02}{variant}.{extension}")
}

/// The tiles of every set in order, and a line for each file that could not be read.
fn read_tiles(files: &Files, sets: &TileSets) -> (Vec<Tile>, Vec<String>) {
    let extension = files.theater().extension;
    let mut broken = Vec::new();
    let mut tiles = Vec::new();
    for set in 0..sets.len() {
        let name = sets.file_name(set).map(str::to_lowercase);
        for number in 1..=sets.tiles_in_set(set) {
            if tiles.len() >= TILE_NUMBERS {
                return (tiles, broken);
            }
            let mut tile = Tile::default();
            if let Some(name) = &name {
                let suffixes =
                    std::iter::once(String::new()).chain(VARIANT_LETTERS.map(String::from));
                for suffix in suffixes {
                    let file = tile_file_name(name, number, &suffix, extension);
                    let Some(bytes) = files.read(&file) else {
                        continue;
                    };
                    match tmp::parse(&bytes) {
                        Ok(template) => {
                            tile.templates.push(template);
                            tile.files.push(file);
                        }
                        Err(e) if e.kind == tmp::ParseErrorKind::NotTileSize => {}
                        Err(e) => broken.push(format!("{file}: {e}")),
                    }
                }
            }
            tiles.push(tile);
        }
    }
    (tiles, broken)
}
