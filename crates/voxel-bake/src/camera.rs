/// Projects a world point to `[screen_x, screen_y_down, view_z]`; smaller `view_z` is closer.
pub fn project(world: [f32; 3], yaw: f32, pitch: f32) -> [f32; 3] {
    let [x, y, z] = world;
    let (s, c) = yaw.sin_cos();
    let g = x * s + y * c;
    let sx = x * c - y * s;
    let sy = g * pitch.sin() - z * pitch.cos();
    let view_z = -g * pitch.cos() - z * pitch.sin();
    [sx, sy, view_z]
}
