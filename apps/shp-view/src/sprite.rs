use voxel_bake::Frame;

/// A flat sprite faces straight up, so light from above leaves its colours as they are.
pub const LIGHT_FROM_ABOVE: [f32; 3] = [0.0, 0.0, 1.0];
const UP: [u8; 3] = [128, 128, 255];
/// In front of the grid everywhere: a sprite is drawn over the ground it stands on.
const NEAREST: f32 = 1.0 - gfx::DEPTH_RANGE;

/// Scales a canvas of palette indices up by `zoom` and centres it on the grid origin.
pub fn frame(canvas: &[u8], size: [u16; 2], zoom: u32) -> Frame {
    let [width, height] = size.map(u32::from);
    let (out_width, out_height) = (width * zoom, height * zoom);
    let mut color = Vec::with_capacity((out_width * out_height) as usize);
    for row in canvas.chunks_exact(width.max(1) as usize) {
        let line: Vec<u8> = row
            .iter()
            .flat_map(|&index| std::iter::repeat_n(index, zoom as usize))
            .collect();
        for _ in 0..zoom {
            color.extend_from_slice(&line);
        }
    }
    let pixels = color.len();
    Frame {
        width: out_width,
        height: out_height,
        origin: [(out_width / 2) as i32, (out_height / 2) as i32],
        color,
        normal: vec![UP; pixels],
        depth: vec![NEAREST; pixels],
        ground: vec![0.0; pixels],
    }
}
