//! Overlays placed on a map: `[OverlayPack]` (a type number per cell) and `[OverlayDataPack]`
//! (a byte per cell, the frame to draw), both base64 blocks compressed with Format80.

use crate::iso::unpack_blocks;
use crate::lcw;

const NUMBERS_SECTION: &str = "OverlayPack";
const DATA_SECTION: &str = "OverlayDataPack";
/// Overlay packs cover a square grid of this many cells a side, whatever the map size; a cell's
/// index is `y * OVERLAY_GRID + x`.
pub const OVERLAY_GRID: usize = 512;
/// The overlay number of a cell without an overlay.
pub const NO_OVERLAY: u8 = 255;

/// An overlay on a cell: its type number and data byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Overlay {
    pub x: i16,
    pub y: i16,
    /// The type's position in the overlay numbering.
    pub number: u8,
    /// The frame to draw: ore density, wall connections, bridge piece.
    pub data: u8,
}

/// The overlays of a map read from `ini`, the number on cells `has_cell` rejects, and why the
/// packs could not be read. A pack that cannot be read gives no overlays at all; a missing or
/// empty one is no overlays (numbers) or data 0 (data).
pub(crate) fn read(
    ini: &ini::Ini,
    has_cell: impl Fn(i16, i16) -> bool,
) -> (Vec<Overlay>, usize, Option<String>) {
    let Some(numbers) = filled_section(ini, NUMBERS_SECTION) else {
        return (Vec::new(), 0, None);
    };
    let numbers = match grid(numbers, NUMBERS_SECTION) {
        Ok(numbers) => numbers,
        Err(message) => return (Vec::new(), 0, Some(message)),
    };
    let data = match filled_section(ini, DATA_SECTION).map(|section| grid(section, DATA_SECTION)) {
        Some(Ok(data)) => data,
        Some(Err(message)) => return (Vec::new(), 0, Some(message)),
        None => vec![0; numbers.len()],
    };
    let mut overlays = Vec::new();
    let mut skipped = 0;
    for (index, (&number, &data)) in numbers.iter().zip(&data).enumerate() {
        if number == NO_OVERLAY {
            continue;
        }
        // The grid is 512 a side, so both fit in i16.
        let x = (index % OVERLAY_GRID) as i16;
        let y = (index / OVERLAY_GRID) as i16;
        if has_cell(x, y) {
            overlays.push(Overlay { x, y, number, data });
        } else {
            skipped += 1;
        }
    }
    // Row-major order is already (y, x).
    (overlays, skipped, None)
}

/// The section `name` when it has any entries.
fn filled_section<'a>(ini: &'a ini::Ini, name: &str) -> Option<&'a ini::Section> {
    ini.section(name)
        .filter(|section| section.entries().next().is_some())
}

/// One pack section unpacked into the full grid.
fn grid(section: &ini::Section, name: &'static str) -> Result<Vec<u8>, String> {
    let raw = unpack_blocks(section, name, |block, raw_len| {
        lcw::decompress(block, raw_len).map_err(|e| (e.offset, e.to_string()))
    })
    .map_err(|e| e.to_string())?;
    let expected = OVERLAY_GRID * OVERLAY_GRID;
    if raw.len() != expected {
        return Err(format!(
            "[{name}] unpacks to {} bytes instead of {expected}",
            raw.len()
        ));
    }
    Ok(raw)
}
