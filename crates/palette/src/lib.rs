//! Palettes of 256 colours: text with one HTML colour per line, or binary `.pal` files.

use std::fmt;

mod builtin;

pub use builtin::BUILTIN;

pub type Palette = [[u8; 3]; 256];

const COLOR_COUNT: usize = 256;
/// A binary palette is 256 RGB triples and nothing else.
pub const PAL_SIZE: usize = COLOR_COUNT * 3;
const SIX_BIT_MAX: u8 = 63;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteError {
    pub line: usize,
    pub kind: PaletteErrorKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteErrorKind {
    NotUtf8,
    BadColor(String),
    WrongCount { found: usize },
    WrongSize { found: usize },
}

impl fmt::Display for PaletteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            PaletteErrorKind::NotUtf8 => write!(f, "the palette file is not UTF-8 text"),
            PaletteErrorKind::BadColor(text) => {
                let shown: String = text.chars().take(32).collect();
                write!(
                    f,
                    "line {}: expected a colour like #abc or #aabbcc, found {shown:?}",
                    self.line
                )
            }
            PaletteErrorKind::WrongCount { found } => {
                write!(
                    f,
                    "a palette must have {COLOR_COUNT} colours, found {found}"
                )
            }
            PaletteErrorKind::WrongSize { found } => {
                write!(
                    f,
                    "a binary palette must be {PAL_SIZE} bytes, found {found}"
                )
            }
        }
    }
}

impl std::error::Error for PaletteError {}

pub fn parse(bytes: &[u8]) -> Result<Palette, PaletteError> {
    let text = std::str::from_utf8(bytes).map_err(|_| PaletteError {
        line: 0,
        kind: PaletteErrorKind::NotUtf8,
    })?;
    let mut palette = [[0u8; 3]; COLOR_COUNT];
    let mut found = 0;
    for (index, line) in text.split_inclusive('\n').enumerate() {
        let trimmed = line.strip_suffix('\n').unwrap_or(line);
        let trimmed = trimmed.strip_suffix('\r').unwrap_or(trimmed);
        let color = parse_color(trimmed).ok_or_else(|| PaletteError {
            line: index + 1,
            kind: PaletteErrorKind::BadColor(trimmed.to_string()),
        })?;
        if let Some(slot) = palette.get_mut(index) {
            *slot = color;
        }
        found += 1;
    }
    if found != COLOR_COUNT {
        return Err(PaletteError {
            line: found,
            kind: PaletteErrorKind::WrongCount { found },
        });
    }
    Ok(palette)
}

/// Binary `.pal`: 256 RGB triples. When no value is above 63 the file holds 6-bit values,
/// which are widened so that 63 becomes 255.
pub fn parse_pal(bytes: &[u8]) -> Result<Palette, PaletteError> {
    if bytes.len() != PAL_SIZE {
        return Err(PaletteError {
            line: 0,
            kind: PaletteErrorKind::WrongSize { found: bytes.len() },
        });
    }
    let six_bit = bytes.iter().all(|&value| value <= SIX_BIT_MAX);
    let widen = |value: u8| {
        if six_bit {
            (value << 2) | (value >> 4)
        } else {
            value
        }
    };
    let mut palette = [[0u8; 3]; COLOR_COUNT];
    let (triples, _) = bytes.as_chunks::<3>();
    for (color, rgb) in palette.iter_mut().zip(triples) {
        *color = rgb.map(widen);
    }
    Ok(palette)
}

/// Either kind: exactly [`PAL_SIZE`] bytes is binary, since a text palette is always longer.
pub fn parse_any(bytes: &[u8]) -> Result<Palette, PaletteError> {
    if bytes.len() == PAL_SIZE {
        parse_pal(bytes)
    } else {
        parse(bytes)
    }
}

fn parse_color(text: &str) -> Option<[u8; 3]> {
    let digits = text.strip_prefix('#')?;
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let hex = |range: std::ops::Range<usize>| u8::from_str_radix(&digits[range], 16).ok();
    match digits.len() {
        3 => Some([hex(0..1)? * 0x11, hex(1..2)? * 0x11, hex(2..3)? * 0x11]),
        6 => Some([hex(0..2)?, hex(2..4)?, hex(4..6)?]),
        _ => None,
    }
}
