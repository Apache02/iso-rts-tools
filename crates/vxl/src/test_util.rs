//! Builds synthetic VXL files for tests.

pub const PALETTE_COUNT_OFFSET: usize = 16;
pub const SECTION_COUNT_OFFSET: usize = 20;
/// 768 bytes of palette, all zero in built files.
pub const PALETTE_OFFSET: usize = 34;
pub const TAILER_COUNT_OFFSET: usize = 24;
pub const TAILER_SIZE: usize = 92;
pub const TAILER_SCALE_OFFSET: usize = 12;
pub const TAILER_MATRIX_OFFSET: usize = 16;
pub const TAILER_BOUNDS_OFFSET: usize = 64;

/// One column: its table index (`x + y * X`) and its `(skip, voxels)` spans.
pub type Column = (usize, Vec<(u8, Vec<(u8, u8)>)>);

/// Builds a one-section file with bounds centred on X/Y and starting at Z = 0.
pub fn build_vxl(size: [u8; 3], columns: &[Column]) -> Vec<u8> {
    let cells = size[0] as usize * size[1] as usize;
    let mut starts = vec![-1i32; cells];
    let mut data = Vec::new();
    for (index, spans) in columns {
        starts[*index] = data.len() as i32;
        for (skip, voxels) in spans {
            data.push(*skip);
            data.push(voxels.len() as u8);
            for (color, normal) in voxels {
                data.push(*color);
                data.push(*normal);
            }
            data.push(voxels.len() as u8);
        }
    }

    let mut body = Vec::new();
    for start in &starts {
        body.extend_from_slice(&start.to_le_bytes());
    }
    let ends_offset = body.len() as u32;
    for start in &starts {
        body.extend_from_slice(&start.to_le_bytes());
    }
    let data_offset = body.len() as u32;
    body.extend_from_slice(&data);

    let mut out = Vec::new();
    out.extend_from_slice(b"Voxel Animation\0");
    for value in [1u32, 1, 1, body.len() as u32] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend_from_slice(&[16, 31]);
    out.extend_from_slice(&[0u8; 768]);

    let mut name = [0u8; 28];
    name[..4].copy_from_slice(b"TEST");
    out.extend_from_slice(&name);
    out.extend_from_slice(&body);

    for value in [0u32, ends_offset, data_offset] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend_from_slice(&(1.0f32 / 12.0).to_le_bytes());
    for value in [
        1.0f32, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0,
    ] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    let half = [size[0] as f32 / 2.0, size[1] as f32 / 2.0];
    for value in [-half[0], -half[1], 0.0, half[0], half[1], size[2] as f32] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend_from_slice(&[size[0], size[1], size[2], 4]);
    out
}
