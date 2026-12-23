//! Builds synthetic `[IsoMapPack5]` sections for tests.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use crate::iso::RECORD_SIZE;
use crate::overlays::{NO_OVERLAY, OVERLAY_GRID};

/// Largest decompressed block, as the game writes them.
pub const BLOCK_SIZE: usize = 8192;
/// Characters of base64 per section line.
pub const LINE_LENGTH: usize = 70;
/// Longest literal run the first byte of an LZO stream can hold.
const SHORT_LITERAL_MAX: usize = 255 - 17;
/// The LZO end-of-stream marker.
const END_MARKER: [u8; 3] = [0x11, 0, 0];

/// Encodes bytes as one LZO1X literal run followed by the end marker.
pub fn lzo_literal(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 8);
    if data.len() <= SHORT_LITERAL_MAX {
        out.push(17 + data.len() as u8);
    } else {
        // A zero instruction holds a long literal run of `18 + extra` bytes.
        out.push(0);
        let mut rest = data.len() - 18;
        while rest > 255 {
            out.push(0);
            rest -= 255;
        }
        out.push(rest as u8);
    }
    out.extend_from_slice(data);
    out.extend_from_slice(&END_MARKER);
    out
}

/// Encodes raw decompressed bytes as the body of an `[IsoMapPack5]` section.
pub fn pack_body(raw: &[u8]) -> String {
    let mut packed = Vec::new();
    for block in raw.chunks(BLOCK_SIZE) {
        let data = lzo_literal(block);
        packed.extend_from_slice(&(data.len() as u16).to_le_bytes());
        packed.extend_from_slice(&(block.len() as u16).to_le_bytes());
        packed.extend_from_slice(&data);
    }
    lines(&packed)
}

/// Longest literal run of one Format80 command.
const LCW_LITERAL_MAX: usize = 0x3f;
/// The Format80 end-of-stream marker.
const LCW_END: u8 = 0x80;

/// Encodes bytes as Format80 literal runs followed by the end marker.
pub fn lcw_literal(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + data.len() / LCW_LITERAL_MAX + 2);
    for run in data.chunks(LCW_LITERAL_MAX) {
        out.push(LCW_END | run.len() as u8);
        out.extend_from_slice(run);
    }
    out.push(LCW_END);
    out
}

/// Encodes raw bytes as the body of an overlay pack section: Format80 blocks of [`BLOCK_SIZE`].
pub fn encode_pack(raw: &[u8]) -> String {
    let mut packed = Vec::new();
    for block in raw.chunks(BLOCK_SIZE) {
        let data = lcw_literal(block);
        packed.extend_from_slice(&(data.len() as u16).to_le_bytes());
        packed.extend_from_slice(&(block.len() as u16).to_le_bytes());
        packed.extend_from_slice(&data);
    }
    lines(&packed)
}

/// Encodes overlays `(x, y, number, data)` as the bodies of `[OverlayPack]` and
/// `[OverlayDataPack]` for the full grid; other cells have no overlay and data 0.
pub fn encode_overlays(entries: &[(i16, i16, u8, u8)]) -> (String, String) {
    let cells = OVERLAY_GRID * OVERLAY_GRID;
    let mut numbers = vec![NO_OVERLAY; cells];
    let mut data = vec![0; cells];
    for &(x, y, number, value) in entries {
        // Positions off the grid are left out.
        let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
            continue;
        };
        if x < OVERLAY_GRID && y < OVERLAY_GRID {
            numbers[y * OVERLAY_GRID + x] = number;
            data[y * OVERLAY_GRID + x] = value;
        }
    }
    (encode_pack(&numbers), encode_pack(&data))
}

/// Base64 of `packed`, as numbered section lines.
fn lines(packed: &[u8]) -> String {
    let text = STANDARD.encode(packed);
    text.as_bytes()
        .chunks(LINE_LENGTH)
        .enumerate()
        .map(|(i, line)| format!("{}={}\n", i + 1, String::from_utf8_lossy(line)))
        .collect()
}

/// Encodes cells `(x, y, tile, level)` as the body of an `[IsoMapPack5]` section.
pub fn encode_iso(cells: &[(i16, i16, i32, u8)]) -> String {
    let mut raw = Vec::with_capacity(cells.len() * RECORD_SIZE);
    for &(x, y, tile, level) in cells {
        raw.extend_from_slice(&x.to_le_bytes());
        raw.extend_from_slice(&y.to_le_bytes());
        raw.extend_from_slice(&tile.to_le_bytes());
        raw.extend_from_slice(&[0, level, 0]);
    }
    pack_body(&raw)
}
