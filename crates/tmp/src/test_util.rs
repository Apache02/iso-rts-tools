//! Builds synthetic tile files for tests.

use crate::{DIAMOND_BYTES, FILE_HEADER_SIZE, FLAG_EXTRA, FLAG_Z, TILE_HEADER_SIZE};

/// Byte that fills the extra fields of a tile without an extra, as in the game's files.
pub const FILL: u8 = 0xCD;

pub struct TestTile {
    pub x: i32,
    pub y: i32,
    pub height: u8,
    pub terrain_type: u8,
    pub ramp_type: u8,
    /// Left and right radar colours.
    pub radar: [[u8; 3]; 2],
    /// Palette index of every diamond pixel.
    pub fill: u8,
    /// Z of every diamond pixel; `None` leaves the z data out.
    pub z: Option<u8>,
    pub extra: Option<TestExtra>,
}

pub struct TestExtra {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub fill: u8,
    /// Z of every extra pixel; written only when the tile has z data too.
    pub z: Option<u8>,
}

impl TestTile {
    /// A tile at the template origin with the given diamond index and no z or extra.
    pub fn plain(fill: u8) -> TestTile {
        TestTile {
            x: 0,
            y: 0,
            height: 0,
            terrain_type: 0,
            ramp_type: 0,
            radar: [[0; 3]; 2],
            fill,
            z: None,
            extra: None,
        }
    }
}

fn tile_bytes(tile: &TestTile) -> Vec<u8> {
    let has_z = tile.z.is_some();
    let mut flags = 0u32;
    let mut body = vec![tile.fill; DIAMOND_BYTES];
    let z_offset = TILE_HEADER_SIZE + body.len();
    if let Some(z) = tile.z {
        flags |= FLAG_Z;
        body.extend(std::iter::repeat_n(z, DIAMOND_BYTES));
    }
    let mut extra_fields = [FILL; 24];
    let (mut extra_offset, mut extra_z_offset) = (0u32, 0u32);
    if let Some(extra) = &tile.extra {
        flags |= FLAG_EXTRA;
        let size = (extra.width * extra.height) as usize;
        extra_offset = (TILE_HEADER_SIZE + body.len()) as u32;
        body.extend(std::iter::repeat_n(extra.fill, size));
        if has_z {
            extra_z_offset = (TILE_HEADER_SIZE + body.len()) as u32;
            body.extend(std::iter::repeat_n(extra.z.unwrap_or(0), size));
        }
        let mut fields = Vec::new();
        fields.extend_from_slice(&extra.x.to_le_bytes());
        fields.extend_from_slice(&extra.y.to_le_bytes());
        fields.extend_from_slice(&extra.width.to_le_bytes());
        fields.extend_from_slice(&extra.height.to_le_bytes());
        extra_fields[..16].copy_from_slice(&fields);
    }
    let mut out = Vec::new();
    out.extend_from_slice(&tile.x.to_le_bytes());
    out.extend_from_slice(&tile.y.to_le_bytes());
    out.extend_from_slice(&extra_offset.to_le_bytes());
    out.extend_from_slice(&(if has_z { z_offset as u32 } else { 0 }).to_le_bytes());
    out.extend_from_slice(&extra_z_offset.to_le_bytes());
    // x_extra, y_extra, extra width and height; the game leaves fill bytes when unused.
    out.extend_from_slice(&extra_fields[..16]);
    // Upper flag bytes hold fill in the game's files.
    out.extend_from_slice(&(flags | 0xCDCD_CD00).to_le_bytes());
    out.extend_from_slice(&[tile.height, tile.terrain_type, tile.ramp_type]);
    out.extend_from_slice(&tile.radar[0]);
    out.extend_from_slice(&tile.radar[1]);
    out.extend_from_slice(&[0; 3]);
    debug_assert_eq!(out.len(), TILE_HEADER_SIZE);
    out.extend_from_slice(&body);
    out
}

/// A tile file with `blocks` columns and rows; `None` blocks are empty.
pub fn build_tmp(blocks: [u32; 2], tiles: &[Option<TestTile>]) -> Vec<u8> {
    build_tmp_sized(blocks, [60, 30], tiles)
}

/// A tile file with a given cell size in its header.
pub fn build_tmp_sized(blocks: [u32; 2], cell: [u32; 2], tiles: &[Option<TestTile>]) -> Vec<u8> {
    let mut out = Vec::new();
    for value in [blocks[0], blocks[1], cell[0], cell[1]] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    let mut data = Vec::new();
    let data_start = FILE_HEADER_SIZE + 4 * tiles.len();
    for tile in tiles {
        match tile {
            Some(tile) => {
                out.extend_from_slice(&((data_start + data.len()) as u32).to_le_bytes());
                data.extend(tile_bytes(tile));
            }
            None => out.extend_from_slice(&0u32.to_le_bytes()),
        }
    }
    out.extend(data);
    out
}
