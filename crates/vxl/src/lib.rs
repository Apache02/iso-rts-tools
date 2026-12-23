//! Reader for the community-documented VXL voxel model format.

use std::fmt;

#[cfg(feature = "test-util")]
pub mod test_util;

const MAGIC: &[u8; 16] = b"Voxel Animation\0";
const SECTION_HEADER_SIZE: usize = 28;
const SECTION_NAME_SIZE: usize = 16;
const TAILER_SIZE: usize = 92;

#[derive(Debug, Clone)]
pub struct Model {
    pub remap: (u8, u8),
    pub palette: [[u8; 3]; 256],
    /// False when the file brings no palette of its own: its header counts none, or all
    /// 256 colours are the same, as in files meant for an outside palette.
    pub has_palette: bool,
    pub sections: Vec<Section>,
}

#[derive(Debug, Clone)]
pub struct Section {
    pub name: String,
    pub size: [u8; 3],
    pub scale: f32,
    pub transform: [[f32; 4]; 3],
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    pub normals_mode: u8,
    pub voxels: Vec<Voxel>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Voxel {
    pub pos: [u8; 3],
    pub color: u8,
    pub normal: u8,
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
    CountMismatch,
    ColumnOverflow,
    SpanMismatch,
    NonFiniteBounds,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let reason = match self.kind {
            ParseErrorKind::Truncated => "the file ends early or an offset points outside it",
            ParseErrorKind::BadMagic => "not a VXL file",
            ParseErrorKind::CountMismatch => "section count does not match the tailer count",
            ParseErrorKind::ColumnOverflow => "column is taller than the model",
            ParseErrorKind::SpanMismatch => "repeated voxel count does not match",
            ParseErrorKind::NonFiniteBounds => "value is not a finite number",
        };
        write!(
            f,
            "field {}, offset {}: {}",
            self.field, self.offset, reason
        )
    }
}

impl std::error::Error for ParseError {}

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

    fn finite(&mut self, field: &'static str) -> Result<f32, ParseError> {
        let offset = self.pos;
        let value = f32::from_bits(self.u32(field)?);
        if value.is_finite() {
            Ok(value)
        } else {
            Err(error(field, offset, ParseErrorKind::NonFiniteBounds))
        }
    }

    fn finite3(&mut self, field: &'static str) -> Result<[f32; 3], ParseError> {
        Ok([
            self.finite(field)?,
            self.finite(field)?,
            self.finite(field)?,
        ])
    }
}

fn error(field: &'static str, offset: usize, kind: ParseErrorKind) -> ParseError {
    ParseError {
        field,
        offset,
        kind,
    }
}

pub fn parse(bytes: &[u8]) -> Result<Model, ParseError> {
    let mut cursor = Cursor::at(bytes, 0);
    if cursor.take(MAGIC.len(), "magic")? != MAGIC {
        return Err(error("magic", 0, ParseErrorKind::BadMagic));
    }
    let palette_count = cursor.u32("palette_count")?;
    let section_count = cursor.u32("section_count")? as usize;
    let tailer_count = cursor.u32("tailer_count")? as usize;
    let body_size = cursor.u32("body_size")? as usize;
    if section_count != tailer_count {
        return Err(error("tailer_count", 24, ParseErrorKind::CountMismatch));
    }
    let remap = (cursor.u8("remap_start")?, cursor.u8("remap_end")?);
    let raw_palette = cursor.take(768, "palette")?;
    let mut palette = [[0u8; 3]; 256];
    for (color, raw) in palette.iter_mut().zip(raw_palette.as_chunks::<3>().0) {
        *color = *raw;
    }
    let has_palette = palette_count > 0 && palette.iter().any(|color| *color != palette[0]);

    let headers_start = cursor.pos;
    let body_start = section_count
        .checked_mul(SECTION_HEADER_SIZE)
        .and_then(|size| size.checked_add(headers_start))
        .filter(|end| *end <= bytes.len())
        .ok_or_else(|| error("section_headers", headers_start, ParseErrorKind::Truncated))?;
    let tailers_start = body_start
        .checked_add(body_size)
        .filter(|end| *end <= bytes.len())
        .ok_or_else(|| error("body", body_start, ParseErrorKind::Truncated))?;
    let tailers_fit = section_count
        .checked_mul(TAILER_SIZE)
        .and_then(|size| size.checked_add(tailers_start))
        .is_some_and(|end| end <= bytes.len());
    if !tailers_fit {
        return Err(error("tailers", tailers_start, ParseErrorKind::Truncated));
    }

    let body = &bytes[body_start..tailers_start];
    let mut sections = Vec::with_capacity(section_count);
    for index in 0..section_count {
        let raw_name = &bytes[headers_start + index * SECTION_HEADER_SIZE..][..SECTION_NAME_SIZE];
        let name_end = raw_name
            .iter()
            .position(|b| *b == 0)
            .unwrap_or(SECTION_NAME_SIZE);
        let name = String::from_utf8_lossy(&raw_name[..name_end]).into_owned();
        let tailer = tailers_start + index * TAILER_SIZE;
        sections.push(parse_section(name, bytes, tailer, body)?);
    }
    Ok(Model {
        remap,
        palette,
        has_palette,
        sections,
    })
}

fn parse_section(
    name: String,
    bytes: &[u8],
    tailer: usize,
    body: &[u8],
) -> Result<Section, ParseError> {
    let mut cursor = Cursor::at(bytes, tailer);
    let starts_offset = cursor.u32("column_starts")? as usize;
    let ends_offset = cursor.u32("column_ends")? as usize;
    let data_offset = cursor.u32("column_data")? as usize;
    let scale = cursor.finite("scale")?;
    let mut transform = [[0.0f32; 4]; 3];
    for value in transform.iter_mut().flatten() {
        *value = cursor.finite("transform")?;
    }
    let bounds_min = cursor.finite3("bounds_min")?;
    let bounds_max = cursor.finite3("bounds_max")?;
    let size = [
        cursor.u8("size_x")?,
        cursor.u8("size_y")?,
        cursor.u8("size_z")?,
    ];
    let normals_mode = cursor.u8("normals_mode")?;

    let table_len = size[0] as usize * size[1] as usize * 4;
    Cursor::at(body, ends_offset).take(table_len, "column_ends")?;
    let voxels = parse_columns(body, starts_offset, data_offset, size)?;
    Ok(Section {
        name,
        size,
        scale,
        transform,
        bounds_min,
        bounds_max,
        normals_mode,
        voxels,
    })
}

fn parse_columns(
    body: &[u8],
    starts_offset: usize,
    data_offset: usize,
    size: [u8; 3],
) -> Result<Vec<Voxel>, ParseError> {
    let mut starts = Cursor::at(body, starts_offset);
    let mut voxels = Vec::new();
    for y in 0..size[1] {
        for x in 0..size[0] {
            let start = starts.i32("column_starts")?;
            if start == -1 {
                continue;
            }
            let column = usize::try_from(start)
                .ok()
                .and_then(|start| start.checked_add(data_offset))
                .ok_or_else(|| error("column_starts", starts.pos, ParseErrorKind::Truncated))?;
            parse_column(body, column, x, y, size[2], &mut voxels)?;
        }
    }
    Ok(voxels)
}

fn parse_column(
    body: &[u8],
    column: usize,
    x: u8,
    y: u8,
    height: u8,
    voxels: &mut Vec<Voxel>,
) -> Result<(), ParseError> {
    let mut cursor = Cursor::at(body, column);
    let mut z = 0usize;
    while z < height as usize {
        let span = cursor.pos;
        let skip = cursor.u8("span_skip")? as usize;
        let count = cursor.u8("span_count")?;
        z += skip;
        if z + count as usize > height as usize {
            return Err(error("span_count", span, ParseErrorKind::ColumnOverflow));
        }
        for _ in 0..count {
            let color = cursor.u8("voxel_color")?;
            let normal = cursor.u8("voxel_normal")?;
            voxels.push(Voxel {
                pos: [x, y, z as u8],
                color,
                normal,
            });
            z += 1;
        }
        if cursor.u8("span_repeat")? != count {
            return Err(error(
                "span_repeat",
                cursor.pos - 1,
                ParseErrorKind::SpanMismatch,
            ));
        }
    }
    Ok(())
}
