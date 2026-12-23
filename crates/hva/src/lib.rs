//! Parses HVA files: the per-frame placement matrices of a VXL model's sections.

use std::fmt;

#[cfg(feature = "test-util")]
pub mod test_util;

/// Bytes of the file name and of each section name.
const NAME_SIZE: usize = 16;
/// Floats in one 3×4 matrix.
const MATRIX_FLOATS: usize = 12;

/// A 3×4 matrix, row by row: rotation in the first three columns, translation in the last.
pub type Matrix = [[f32; 4]; 3];

#[derive(Debug, Clone, PartialEq)]
pub struct Hva {
    pub name: String,
    pub sections: Vec<String>,
    /// One matrix per section in every frame: `frames[frame][section]`.
    pub frames: Vec<Vec<Matrix>>,
}

impl Hva {
    /// The matrix of `section` in `frame`, if both exist.
    pub fn matrix(&self, frame: usize, section: usize) -> Option<&Matrix> {
        self.frames.get(frame)?.get(section)
    }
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
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let reason = match self.kind {
            ParseErrorKind::Truncated => "the file ends early",
        };
        write!(
            f,
            "field {}, offset {}: {}",
            self.field, self.offset, reason
        )
    }
}

impl std::error::Error for ParseError {}

fn truncated(field: &'static str, offset: usize) -> ParseError {
    ParseError {
        field,
        offset,
        kind: ParseErrorKind::Truncated,
    }
}

/// `len` bytes at `at`, or an error naming `field`.
fn take<'a>(
    bytes: &'a [u8],
    at: usize,
    len: usize,
    field: &'static str,
) -> Result<&'a [u8], ParseError> {
    at.checked_add(len)
        .and_then(|end| bytes.get(at..end))
        .ok_or_else(|| truncated(field, at.min(bytes.len())))
}

fn u32_at(bytes: &[u8], at: usize, field: &'static str) -> Result<u32, ParseError> {
    let raw = take(bytes, at, 4, field)?;
    Ok(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]))
}

/// A NUL-padded name.
fn name(raw: &[u8]) -> String {
    let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    raw[..end].iter().map(|&b| char::from(b)).collect()
}

/// Reads an HVA file: a 16-byte name, the frame and section counts, the section names, then
/// for each frame one 3×4 little-endian `f32` matrix per section.
pub fn parse(bytes: &[u8]) -> Result<Hva, ParseError> {
    let file_name = name(take(bytes, 0, NAME_SIZE, "name")?);
    let frame_count = u32_at(bytes, NAME_SIZE, "frame_count")? as usize;
    // A file cannot hold more frames than it has bytes, even with no sections; checking keeps a
    // huge count from reserving memory for frames that are not there.
    if frame_count > bytes.len() {
        return Err(truncated("frame_count", NAME_SIZE));
    }
    let section_count = u32_at(bytes, NAME_SIZE + 4, "section_count")? as usize;
    let names_at = NAME_SIZE + 8;
    let names_len = section_count
        .checked_mul(NAME_SIZE)
        .ok_or_else(|| truncated("section_names", names_at))?;
    let names = take(bytes, names_at, names_len, "section_names")?;
    let sections = names
        .as_chunks::<NAME_SIZE>()
        .0
        .iter()
        .map(|raw| name(raw))
        .collect();
    let matrices_at = names_at + names_len;
    let matrix_size = MATRIX_FLOATS * 4;
    let matrices_len = frame_count
        .checked_mul(section_count)
        .and_then(|count| count.checked_mul(matrix_size))
        .ok_or_else(|| truncated("matrices", matrices_at))?;
    let raw = take(bytes, matrices_at, matrices_len, "matrices")?;
    let mut matrices = raw.chunks_exact(matrix_size).map(|chunk| {
        let mut matrix = [[0.0f32; 4]; 3];
        for (value, raw) in matrix.iter_mut().flatten().zip(chunk.as_chunks::<4>().0) {
            *value = f32::from_le_bytes(*raw);
        }
        matrix
    });
    let frames = (0..frame_count)
        .map(|_| matrices.by_ref().take(section_count).collect())
        .collect();
    Ok(Hva {
        name: file_name,
        sections,
        frames,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::build_hva;

    fn matrix(seed: f32) -> Matrix {
        let mut m = [[0.0; 4]; 3];
        for (i, value) in m.iter_mut().flatten().enumerate() {
            *value = seed + i as f32;
        }
        m
    }

    fn sample() -> Vec<u8> {
        build_hva(
            "tank",
            &["body", "light"],
            &[
                vec![matrix(0.0), matrix(100.0)],
                vec![matrix(200.0), matrix(300.0)],
            ],
        )
    }

    #[test]
    fn parses_names_and_matrices() {
        let hva = parse(&sample()).unwrap();
        assert_eq!(hva.name, "tank");
        assert_eq!(hva.sections, ["body", "light"]);
        assert_eq!(hva.frames.len(), 2);
        assert_eq!(hva.matrix(0, 1), Some(&matrix(100.0)));
        assert_eq!(hva.matrix(1, 0), Some(&matrix(200.0)));
        assert_eq!(hva.matrix(2, 0), None);
        assert_eq!(hva.matrix(0, 2), None);
    }

    #[test]
    fn every_truncation_is_an_error() {
        let bytes = sample();
        for len in 0..bytes.len() {
            let error = parse(&bytes[..len]).expect_err("truncated file must fail");
            assert_eq!(error.kind, ParseErrorKind::Truncated, "length {len}");
            assert!(error.offset <= len, "length {len}: offset {}", error.offset);
        }
    }

    #[test]
    fn section_count_overflow_is_an_error() {
        let mut bytes = build_hva("x", &[], &[]);
        bytes[NAME_SIZE + 4..NAME_SIZE + 8].copy_from_slice(&u32::MAX.to_le_bytes());
        let error = parse(&bytes).unwrap_err();
        assert_eq!(error.field, "section_names");
    }

    #[test]
    fn huge_frame_count_without_sections_is_an_error() {
        let mut bytes = build_hva("x", &[], &[]);
        bytes[NAME_SIZE..NAME_SIZE + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        let error = parse(&bytes).unwrap_err();
        assert_eq!(error.field, "frame_count");
    }

    #[test]
    fn frame_count_overflow_is_an_error() {
        let mut bytes = build_hva("x", &["a"], &[vec![matrix(0.0)]]);
        bytes[NAME_SIZE..NAME_SIZE + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        let error = parse(&bytes).unwrap_err();
        assert_eq!(error.field, "frame_count");
        // A count the file could hold by bytes but not by matrices fails on the matrices.
        bytes[NAME_SIZE..NAME_SIZE + 4].copy_from_slice(&3u32.to_le_bytes());
        assert_eq!(parse(&bytes).unwrap_err().field, "matrices");
    }
}
