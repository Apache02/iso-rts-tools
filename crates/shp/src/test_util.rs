//! Builds synthetic SHP files for tests.

pub const HEADER_SIZE: usize = 8;
pub const FRAME_HEADER_SIZE: usize = 24;
pub const FRAME_FLAGS_OFFSET: usize = 8;
pub const FRAME_DATA_OFFSET: usize = 20;

pub struct TestFrame {
    pub rect: [u16; 4],
    pub flags: u32,
    /// Stored frame data; `None` writes a data offset of 0.
    pub data: Option<Vec<u8>>,
}

/// Encodes one line with a self-counting length and zero runs.
pub fn rle_line(pixels: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    let mut index = 0;
    while index < pixels.len() {
        if pixels[index] == 0 {
            let run = pixels[index..]
                .iter()
                .take(255)
                .take_while(|&&p| p == 0)
                .count();
            body.extend_from_slice(&[0, run as u8]);
            index += run;
        } else {
            body.push(pixels[index]);
            index += 1;
        }
    }
    let mut line = ((body.len() + 2) as u16).to_le_bytes().to_vec();
    line.extend_from_slice(&body);
    line
}

/// Encodes a frame of `width`-pixel rows line by line.
pub fn rle_frame(pixels: &[u8], width: usize) -> Vec<u8> {
    pixels.chunks_exact(width).flat_map(rle_line).collect()
}

pub fn build_shp(size: [u16; 2], frames: &[TestFrame]) -> Vec<u8> {
    let mut out = Vec::new();
    for value in [0, size[0], size[1], frames.len() as u16] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    let mut data_at = HEADER_SIZE + FRAME_HEADER_SIZE * frames.len();
    let mut data = Vec::new();
    for frame in frames {
        for value in frame.rect {
            out.extend_from_slice(&value.to_le_bytes());
        }
        out.extend_from_slice(&frame.flags.to_le_bytes());
        out.extend_from_slice(&[10, 20, 30, 0]);
        out.extend_from_slice(&[0; 4]);
        let offset = match &frame.data {
            Some(bytes) => {
                let offset = data_at;
                data.extend_from_slice(bytes);
                data_at += bytes.len();
                offset
            }
            None => 0,
        };
        out.extend_from_slice(&(offset as u32).to_le_bytes());
    }
    out.extend_from_slice(&data);
    out
}
