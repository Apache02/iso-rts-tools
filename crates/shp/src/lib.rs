//! Reader for the community-documented SHP sprite format of Tiberian Sun and later.

use std::fmt;

#[cfg(feature = "test-util")]
pub mod test_util;

/// Set when lines are stored with zero-run encoding.
pub const FLAG_RLE: u32 = 2;

#[derive(Debug, Clone)]
pub struct Shp {
    pub width: u16,
    pub height: u16,
    pub frames: Vec<Frame>,
}

/// A frame's stored rectangle inside the full canvas.
#[derive(Debug, Clone)]
pub struct Frame {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
    pub flags: u32,
    pub radar_color: [u8; 3],
    /// Palette indices row by row, `width * height` of them; 0 is transparent.
    pub pixels: Vec<u8>,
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
    BadMagic,
    FrameOutsideCanvas,
    BadLineLength,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let reason = match self.kind {
            ParseErrorKind::Truncated => "the file ends early or an offset points outside it",
            ParseErrorKind::BadMagic => "not a SHP file",
            ParseErrorKind::FrameOutsideCanvas => "frame lies outside the canvas",
            ParseErrorKind::BadLineLength => "line length is shorter than its own field",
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

    fn u16(&mut self, field: &'static str) -> Result<u16, ParseError> {
        let raw = self.take(2, field)?;
        Ok(u16::from_le_bytes([raw[0], raw[1]]))
    }

    fn u32(&mut self, field: &'static str) -> Result<u32, ParseError> {
        let raw = self.take(4, field)?;
        Ok(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]))
    }
}

pub fn parse(bytes: &[u8]) -> Result<Shp, ParseError> {
    let mut cursor = Cursor::at(bytes, 0);
    if cursor.u16("header zero")? != 0 {
        return Err(error("header zero", 0, ParseErrorKind::BadMagic));
    }
    let width = cursor.u16("canvas width")?;
    let height = cursor.u16("canvas height")?;
    let count = cursor.u16("frame count")?;

    let mut frames = Vec::with_capacity(count.into());
    for _ in 0..count {
        let header = cursor.pos;
        let x = cursor.u16("frame x")?;
        let y = cursor.u16("frame y")?;
        let frame_width = cursor.u16("frame width")?;
        let frame_height = cursor.u16("frame height")?;
        let flags = cursor.u32("frame flags")?;
        let color = cursor.take(4, "radar colour")?;
        cursor.take(4, "reserved")?;
        let offset = cursor.u32("data offset")? as usize;

        // An offset of 0 marks a frame with nothing to draw.
        if offset == 0 {
            frames.push(Frame {
                x,
                y,
                width: 0,
                height: 0,
                flags,
                radar_color: [color[0], color[1], color[2]],
                pixels: Vec::new(),
            });
            continue;
        }
        let fits = |start: u16, len: u16, limit: u16| {
            u32::from(start) + u32::from(len) <= u32::from(limit)
        };
        if !fits(x, frame_width, width) || !fits(y, frame_height, height) {
            return Err(error(
                "frame rectangle",
                header,
                ParseErrorKind::FrameOutsideCanvas,
            ));
        }
        let (w, h) = (usize::from(frame_width), usize::from(frame_height));
        let pixels = if flags & FLAG_RLE != 0 {
            decode_lines(bytes, offset, w, h)?
        } else {
            Cursor::at(bytes, offset)
                .take(w * h, "frame pixels")?
                .to_vec()
        };
        frames.push(Frame {
            x,
            y,
            width: frame_width,
            height: frame_height,
            flags,
            radar_color: [color[0], color[1], color[2]],
            pixels,
        });
    }
    Ok(Shp {
        width,
        height,
        frames,
    })
}

/// Each line: a `u16` length that counts itself, then literals where `0, n` is n transparent
/// pixels.
fn decode_lines(
    bytes: &[u8],
    offset: usize,
    width: usize,
    height: usize,
) -> Result<Vec<u8>, ParseError> {
    let mut cursor = Cursor::at(bytes, offset);
    let mut pixels = Vec::new();
    for _ in 0..height {
        let start = cursor.pos;
        let length = usize::from(cursor.u16("line length")?);
        let Some(body) = length.checked_sub(2) else {
            return Err(error("line length", start, ParseErrorKind::BadLineLength));
        };
        let mut line = Cursor::at(cursor.take(body, "line data")?, 0);
        let line_start = pixels.len();
        while line.pos < body {
            let value = line.u8("line data")?;
            if value == 0 {
                let run = line
                    .u8("zero run")
                    .map_err(|_| error("zero run", start + 2 + body, ParseErrorKind::Truncated))?;
                pixels.resize(pixels.len() + usize::from(run), 0);
            } else {
                pixels.push(value);
            }
        }
        // Each line starts at its own place in the frame: one that stops early is transparent
        // to its end, and pixels past the width are dropped, as files run over by a pixel.
        pixels.resize(line_start + width, 0);
    }
    Ok(pixels)
}

impl Shp {
    /// The frame drawn onto the full canvas, `width * height` indices with 0 around it.
    pub fn canvas(&self, index: usize) -> Option<Vec<u8>> {
        let frame = self.frames.get(index)?;
        let canvas_width = usize::from(self.width);
        let mut canvas = vec![0u8; canvas_width * usize::from(self.height)];
        let (x, y, w) = (
            usize::from(frame.x),
            usize::from(frame.y),
            usize::from(frame.width),
        );
        if w > 0 {
            for (row, line) in frame.pixels.chunks_exact(w).enumerate() {
                let start = (y + row) * canvas_width + x;
                canvas[start..start + w].copy_from_slice(line);
            }
        }
        Some(canvas)
    }
}
