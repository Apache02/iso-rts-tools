//! Reader for the terrain tile files (TMP) of Tiberian Sun and later.
//!
//! A file is a template of blocks; each non-empty block is one cell's tile: a 60×30 diamond of
//! palette indices, optional z data per pixel and an optional extra rectangle (cliff faces,
//! slope edges) with its own z data.

use std::fmt;

#[cfg(feature = "test-util")]
pub mod test_util;

/// Width of a tile's diamond in pixels.
pub const CELL_WIDTH: u32 = 60;
/// Height of a tile's diamond in pixels.
pub const CELL_HEIGHT: u32 = 30;
/// Stored pixels of a diamond: rows 4, 8, …, 60, 56, …, 4 wide.
pub const DIAMOND_BYTES: usize = 900;
/// Size of the file header: block counts and cell size.
pub const FILE_HEADER_SIZE: usize = 16;
/// Size of a tile header.
pub const TILE_HEADER_SIZE: usize = 52;
/// Bytes of one radar colour in a tile header: red, green, blue.
const RADAR_COLOUR_BYTES: usize = 3;
/// Tile flag: the tile has an extra rectangle.
pub const FLAG_EXTRA: u32 = 1;
/// Tile flag: the tile has z data.
pub const FLAG_Z: u32 = 2;
/// Only the low byte of the flags is meaningful; the rest is fill.
const FLAG_MASK: u32 = 0xFF;
/// Most blocks a template may have.
pub const MAX_BLOCKS: u64 = 4096;
/// Most pixels an extra rectangle may have.
pub const MAX_EXTRA_PIXELS: u64 = 1 << 20;
/// The parsed tiles may take at most this many times the file's size: blocks can share one
/// tile's bytes, and each block gets its own copy.
const MAX_EXPANSION: u64 = 8;
/// Bytes a parsed tile takes for its diamond and diamond z.
const DIAMOND_COST: u64 = 2 * (CELL_WIDTH as u64) * (CELL_HEIGHT as u64);
/// Rows of a diamond that hold pixels; the last of the 30 rows stays empty.
const DIAMOND_ROWS: usize = 29;
/// Diamond rows widen by this many pixels per row, then narrow again.
const ROW_STEP: usize = 4;

/// A tile file: `blocks_x × blocks_y` blocks, row by row; `None` is an empty block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    pub blocks_x: u32,
    pub blocks_y: u32,
    pub blocks: Vec<Option<Tile>>,
}

/// One cell's tile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tile {
    /// Position of the diamond's top-left corner inside the template, in pixels.
    pub x: i32,
    pub y: i32,
    pub height: u8,
    pub terrain_type: u8,
    pub ramp_type: u8,
    /// Radar colours of the diamond's left and right halves.
    pub radar_left: [u8; 3],
    pub radar_right: [u8; 3],
    /// 60×30 palette indices, row by row; 0 outside the diamond.
    pub diamond: Vec<u8>,
    /// 60×30 z values, how far each pixel's ground is above the diamond's bottom; 0 when absent.
    pub diamond_z: Vec<u8>,
    pub extra: Option<Extra>,
}

/// The part of a tile outside its diamond.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extra {
    /// Position of the top-left corner inside the template, in pixels.
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    /// Palette indices row by row; 0 is transparent.
    pub pixels: Vec<u8>,
    /// Z values like the diamond's; zeros when the tile has no z data.
    pub z: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub field: &'static str,
    pub offset: usize,
    pub kind: ParseErrorKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseErrorKind {
    Truncated,
    /// The cell size is not 60×30: another kind of file, such as an SHP sprite.
    NotTileSize,
    TooLarge,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let reason = match self.kind {
            ParseErrorKind::Truncated => "the file ends early or an offset points outside it",
            ParseErrorKind::NotTileSize => "not a 60×30 terrain tile file",
            ParseErrorKind::TooLarge => "the size is larger than any tile file",
        };
        write!(
            f,
            "field {}, offset {}: {}",
            self.field, self.offset, reason
        )
    }
}

impl std::error::Error for ParseError {}

fn error(field: &'static str, offset: usize, kind: ParseErrorKind) -> ParseError {
    ParseError {
        field,
        offset,
        kind,
    }
}

struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn at(bytes: &'a [u8], pos: usize) -> Self {
        Self { bytes, pos }
    }

    fn take(&mut self, len: usize, field: &'static str) -> Result<&'a [u8], ParseError> {
        let found = self
            .pos
            .checked_add(len)
            .and_then(|end| self.bytes.get(self.pos..end));
        let Some(slice) = found else {
            return Err(error(field, self.pos, ParseErrorKind::Truncated));
        };
        self.pos += len;
        Ok(slice)
    }

    fn u8(&mut self, field: &'static str) -> Result<u8, ParseError> {
        Ok(self.take(1, field)?[0])
    }

    fn u32(&mut self, field: &'static str) -> Result<u32, ParseError> {
        let raw = self.take(4, field)?;
        Ok(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]))
    }

    fn i32(&mut self, field: &'static str) -> Result<i32, ParseError> {
        Ok(self.u32(field)? as i32)
    }
}

/// Reads a tile file from bytes.
pub fn parse(bytes: &[u8]) -> Result<Template, ParseError> {
    let mut header = Cursor::at(bytes, 0);
    let blocks_x = header.u32("blocks_x")?;
    let blocks_y = header.u32("blocks_y")?;
    let cell_width = header.u32("cell_width")?;
    let cell_height = header.u32("cell_height")?;
    if (cell_width, cell_height) != (CELL_WIDTH, CELL_HEIGHT) {
        return Err(error("cell_width", 8, ParseErrorKind::NotTileSize));
    }
    let count = u64::from(blocks_x) * u64::from(blocks_y);
    if count > MAX_BLOCKS {
        return Err(error("blocks_x", 0, ParseErrorKind::TooLarge));
    }
    let mut blocks = Vec::with_capacity(count as usize);
    let mut budget = (bytes.len() as u64).saturating_mul(MAX_EXPANSION);
    for _ in 0..count {
        let offset = header.u32("block offset")? as usize;
        blocks.push(match offset {
            0 => None,
            offset => Some(tile(bytes, offset, &mut budget)?),
        });
    }
    Ok(Template {
        blocks_x,
        blocks_y,
        blocks,
    })
}

/// Reads a block of `len` bytes at `base + offset`, where `offset` comes from a tile header.
fn block<'a>(
    bytes: &'a [u8],
    base: usize,
    offset: u32,
    len: usize,
    field: &'static str,
) -> Result<&'a [u8], ParseError> {
    let start = base
        .checked_add(offset as usize)
        .ok_or_else(|| error(field, base, ParseErrorKind::Truncated))?;
    Cursor::at(bytes, start).take(len, field)
}

/// Takes `cost` bytes from what the parse may still allocate.
fn spend(budget: &mut u64, cost: u64, offset: usize) -> Result<(), ParseError> {
    *budget = budget
        .checked_sub(cost)
        .ok_or_else(|| error("block offset", offset, ParseErrorKind::TooLarge))?;
    Ok(())
}

fn tile(bytes: &[u8], base: usize, budget: &mut u64) -> Result<Tile, ParseError> {
    spend(budget, DIAMOND_COST, base)?;
    let mut cursor = Cursor::at(bytes, base);
    let x = cursor.i32("x")?;
    let y = cursor.i32("y")?;
    let extra_offset = cursor.u32("extra_offset")?;
    let z_offset = cursor.u32("z_offset")?;
    let extra_z_offset = cursor.u32("extra_z_offset")?;
    let x_extra = cursor.i32("x_extra")?;
    let y_extra = cursor.i32("y_extra")?;
    let extra_width = cursor.u32("extra_width")?;
    let extra_height = cursor.u32("extra_height")?;
    let flags = cursor.u32("flags")? & FLAG_MASK;
    let height = cursor.u8("height")?;
    let terrain_type = cursor.u8("terrain_type")?;
    let ramp_type = cursor.u8("ramp_type")?;
    let radar = |cursor: &mut Cursor, field| -> Result<[u8; 3], ParseError> {
        let bytes = cursor.take(RADAR_COLOUR_BYTES, field)?;
        Ok([bytes[0], bytes[1], bytes[2]])
    };
    let radar_left = radar(&mut cursor, "radar_left")?;
    let radar_right = radar(&mut cursor, "radar_right")?;
    // Padding.
    cursor.take(TILE_HEADER_SIZE - (cursor.pos - base), "padding")?;

    let diamond = unpack_diamond(cursor.take(DIAMOND_BYTES, "diamond")?);
    let has_z = flags & FLAG_Z != 0;
    let diamond_z = if has_z {
        unpack_diamond(block(bytes, base, z_offset, DIAMOND_BYTES, "z data")?)
    } else {
        vec![0; (CELL_WIDTH * CELL_HEIGHT) as usize]
    };
    let extra = if flags & FLAG_EXTRA != 0 {
        let size = u64::from(extra_width) * u64::from(extra_height);
        if size > MAX_EXTRA_PIXELS {
            return Err(error("extra_width", base + 28, ParseErrorKind::TooLarge));
        }
        // The extra's pixels and z.
        spend(budget, 2 * size, base)?;
        let size = size as usize;
        let pixels = block(bytes, base, extra_offset, size, "extra")?.to_vec();
        let z = if has_z {
            block(bytes, base, extra_z_offset, size, "extra z data")?.to_vec()
        } else {
            vec![0; size]
        };
        Some(Extra {
            x: x_extra,
            y: y_extra,
            width: extra_width,
            height: extra_height,
            pixels,
            z,
        })
    } else {
        None
    };
    Ok(Tile {
        x,
        y,
        height,
        terrain_type,
        ramp_type,
        radar_left,
        radar_right,
        diamond,
        diamond_z,
        extra,
    })
}

/// Spreads the 900 stored diamond bytes into a 60×30 image, 0 outside the diamond.
fn unpack_diamond(stored: &[u8]) -> Vec<u8> {
    let width = CELL_WIDTH as usize;
    let mut image = vec![0; width * CELL_HEIGHT as usize];
    let mut source = 0;
    for row in 0..DIAMOND_ROWS {
        let half = DIAMOND_ROWS / 2;
        let steps = if row <= half {
            row + 1
        } else {
            DIAMOND_ROWS - row
        };
        let row_width = steps * ROW_STEP;
        let start = row * width + (width - row_width) / 2;
        image[start..start + row_width].copy_from_slice(&stored[source..source + row_width]);
        source += row_width;
    }
    image
}
