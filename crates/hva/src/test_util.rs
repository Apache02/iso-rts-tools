//! Builds HVA files for tests.

use crate::{MATRIX_FLOATS, NAME_SIZE};

/// An HVA file with `sections` named sections and one matrix per section in each of `frames`.
pub fn build_hva(name: &str, sections: &[&str], frames: &[Vec<[[f32; 4]; 3]>]) -> Vec<u8> {
    let mut bytes = Vec::new();
    push_name(&mut bytes, name);
    bytes.extend_from_slice(&(frames.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&(sections.len() as u32).to_le_bytes());
    for section in sections {
        push_name(&mut bytes, section);
    }
    for frame in frames {
        assert_eq!(frame.len(), sections.len(), "one matrix per section");
        for matrix in frame {
            for value in matrix.iter().flatten() {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
    }
    debug_assert_eq!(MATRIX_FLOATS, 12);
    bytes
}

fn push_name(bytes: &mut Vec<u8>, name: &str) {
    let mut field = [0u8; NAME_SIZE];
    let raw = name.as_bytes();
    let len = raw.len().min(NAME_SIZE);
    field[..len].copy_from_slice(&raw[..len]);
    bytes.extend_from_slice(&field);
}
