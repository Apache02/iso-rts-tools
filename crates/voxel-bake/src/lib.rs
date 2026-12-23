//! Turns a voxel model and a view into a frame the renderer can draw.

mod camera;
mod normals;

pub use camera::project;
pub use normals::{RA2_MODE, TS_MODE, file_normal};

use vxl::{Model, Section};

/// A section's placement: rotation in the first three columns, translation in the last.
pub type Transform = [[f32; 4]; 3];

/// How far a tilting unit leans on a ramp, in degrees.
pub const SLOPE_DEGREES: f32 = 27.5;
/// The highest ramp type a unit leans on; double ramps and the rest keep it level.
const LAST_TILTING_RAMP: u8 = 16;
/// The direction of each tilting ramp's axis, in degrees clockwise from screen right, ramps 1
/// to 16. From WorldAlteringEditor (CnCNet, by the WorldAlteringEditor authors, GPL-3.0),
/// `VxlRenderer.SlopeAxisZAngles`.
const RAMP_AXIS_DEGREES: [f32; LAST_TILTING_RAMP as usize] = [
    135.0, -135.0, -45.0, 45.0, 180.0, -90.0, 0.0, 90.0, 180.0, -90.0, 0.0, 90.0, 180.0, -90.0,
    0.0, 90.0,
];
/// Map facings per full turn.
const MAP_FACINGS: u32 = 256;
/// The bake facing of map facing 0 (north, screen up-right): bake facing 0 points up and bake
/// facings run clockwise.
const MAP_NORTH_BAKE_FACING: u32 = FACINGS as u32 / 8;

/// Which normals lighting uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Normals {
    /// Derived from the shape: towards the empty neighbours.
    Shape,
    /// The file's own, from the table its normals mode names; the shape's where it has none.
    File,
}

pub const FACINGS: u8 = 32;
pub const MAX_FRAME_SIZE: u32 = 8192;
pub const GAME_YAW: f32 = std::f32::consts::FRAC_PI_4;
pub const GAME_PITCH: f32 = std::f32::consts::FRAC_PI_6;

/// VXL models are right-handed (+X forward, +Y left, +Z up); the bake's world turns the other
/// way, so model Y is flipped. With 1.0 every model came out mirrored left to right.
const MODEL_Y_SIGN: f32 = -1.0;
/// Model +X points to the top of the screen at facing 0.
const FACING_ZERO_DEGREES: f32 = -135.0;
const VOXEL_SIDE_FACTOR: f32 = 1.75;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub yaw: f32,
    pub pitch: f32,
    pub facing: u8,
    pub pixels_per_voxel: u32,
    /// The ramp type of the cell the model stands on; ramps 1 to 16 tilt it, 0 is level.
    pub ramp: u8,
}

#[derive(Debug, Clone, Copy)]
struct PreparedVoxel {
    position: [f32; 3],
    normal: [f32; 3],
    color: u8,
}

#[derive(Debug, Clone)]
pub struct Prepared {
    sections: Vec<Vec<PreparedVoxel>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub origin: [i32; 2],
    pub color: Vec<u8>,
    pub normal: Vec<[u8; 3]>,
    pub depth: Vec<f32>,
    /// Per pixel, the screen row of the drawn voxel's ground point (straight below it) relative
    /// to `origin`, in pixels; 0 where nothing is drawn.
    pub ground: Vec<f32>,
}

/// The placement of section `index`: frame 0 of `hva` when it has that section, its
/// translation multiplied by the section's scale (as WorldAlteringEditor does); otherwise the
/// section's own tailer transform.
pub fn section_transform(section: &Section, hva: Option<&hva::Hva>, index: usize) -> Transform {
    let Some(matrix) = hva.and_then(|hva| hva.matrix(0, index)) else {
        return section.transform;
    };
    let mut placed = *matrix;
    for row in &mut placed {
        row[3] *= section.scale;
    }
    placed
}

/// World-space centre of a voxel: through the section bounds, then its matrix.
pub fn voxel_center(section: &Section, pos: [u8; 3]) -> [f32; 3] {
    voxel_center_with(section, &section.transform, pos)
}

fn voxel_center_with(section: &Section, transform: &Transform, pos: [u8; 3]) -> [f32; 3] {
    let mut local = [0.0f32; 3];
    for axis in 0..3 {
        let min = section.bounds_min[axis];
        let extent = section.bounds_max[axis] - min;
        local[axis] = min + (pos[axis] as f32 + 0.5) * extent / section.size[axis] as f32;
    }
    let mut world = rotate(transform, local);
    for (value, row) in world.iter_mut().zip(transform) {
        *value += row[3];
    }
    world[1] *= MODEL_Y_SIGN;
    world
}

/// The direction of a ramp's tilt axis on the ground, a unit vector in world space; `None` for
/// a level cell or a ramp a unit does not lean on.
pub fn ramp_axis(ramp: u8) -> Option<[f32; 2]> {
    if ramp == 0 || ramp > LAST_TILTING_RAMP {
        return None;
    }
    let angle = RAMP_AXIS_DEGREES[usize::from(ramp - 1)].to_radians();
    let (s, c) = GAME_YAW.sin_cos();
    // Screen right on the ground is (c, -s), away from the viewer is (-s, -c); the angle turns
    // clockwise from screen right.
    let (sin_a, cos_a) = angle.sin_cos();
    Some([cos_a * c + sin_a * s, -cos_a * s + sin_a * c])
}

/// `point` leaned as a unit on `ramp` leans: turned by [`SLOPE_DEGREES`] about the ramp's
/// axis through the origin; unchanged on a level cell.
pub fn tilt_point(ramp: u8, point: [f32; 3]) -> [f32; 3] {
    let Some([ax, ay]) = ramp_axis(ramp) else {
        return point;
    };
    // Turned the way that raises the side towards the top of the ramp.
    let (sin, cos) = (-SLOPE_DEGREES).to_radians().sin_cos();
    let axis = [ax, ay, 0.0];
    let [px, py, pz] = point;
    let cross = [ay * pz, -ax * pz, ax * py - ay * px];
    let along = ax * px + ay * py;
    [0, 1, 2].map(|i| point[i] * cos + cross[i] * sin + axis[i] * along * (1.0 - cos))
}

/// The bake facing (0 to [`FACINGS`] − 1) of a map facing: 0 is north, which points up-right
/// on screen, and facings turn clockwise, 256 to a full turn.
pub fn bake_facing(map_facing: u8) -> u8 {
    let step = MAP_FACINGS / u32::from(FACINGS);
    let rounded = (u32::from(map_facing) + step / 2) / step;
    ((rounded + MAP_NORTH_BAKE_FACING) % u32::from(FACINGS)) as u8
}

fn rotate(m: &Transform, v: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

/// Normals derived from shape: the sum of offsets towards empty neighbours.
pub fn voxel_normals(section: &Section) -> Vec<[f32; 3]> {
    let [sx, sy, sz] = section.size.map(i32::from);
    let index = |x: i32, y: i32, z: i32| (x + y * sx + z * sx * sy) as usize;
    let mut occupied = vec![false; (sx * sy * sz) as usize];
    for voxel in &section.voxels {
        let [x, y, z] = voxel.pos.map(i32::from);
        occupied[index(x, y, z)] = true;
    }
    let is_empty = |x: i32, y: i32, z: i32| {
        x < 0 || y < 0 || z < 0 || x >= sx || y >= sy || z >= sz || !occupied[index(x, y, z)]
    };
    section
        .voxels
        .iter()
        .map(|voxel| {
            let [x, y, z] = voxel.pos.map(i32::from);
            let mut sum = [0.0f32; 3];
            for dz in -1..=1 {
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        if (dx, dy, dz) != (0, 0, 0) && is_empty(x + dx, y + dy, z + dz) {
                            sum[0] += dx as f32;
                            sum[1] += dy as f32;
                            sum[2] += dz as f32;
                        }
                    }
                }
            }
            normalize_or_up(sum)
        })
        .collect()
}

fn normalize_or_up(v: [f32; 3]) -> [f32; 3] {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if length < 1e-6 {
        [0.0, 0.0, 1.0]
    } else {
        [v[0] / length, v[1] / length, v[2] / length]
    }
}

/// The model placed by its tailers, with normals from its shape.
pub fn prepare(model: &Model) -> Prepared {
    prepare_with(model, None, Normals::Shape)
}

/// The model placed by frame 0 of `hva` where it has a section's matrix (the tailer elsewhere),
/// with the normals `normals` asks for.
pub fn prepare_with(model: &Model, hva: Option<&hva::Hva>, normals: Normals) -> Prepared {
    let sections = model
        .sections
        .iter()
        .enumerate()
        .map(|(index, section)| {
            let transform = section_transform(section, hva, index);
            let shape_normals = voxel_normals(section);
            section
                .voxels
                .iter()
                .zip(shape_normals)
                .map(|(voxel, shape_normal)| {
                    let normal = match normals {
                        Normals::File => {
                            file_normal(section.normals_mode, voxel.normal).unwrap_or(shape_normal)
                        }
                        Normals::Shape => shape_normal,
                    };
                    let mut world_normal = rotate(&transform, normal);
                    world_normal[1] *= MODEL_Y_SIGN;
                    PreparedVoxel {
                        position: voxel_center_with(section, &transform, voxel.pos),
                        normal: normalize_or_up(world_normal),
                        color: voxel.color,
                    }
                })
                .collect()
        })
        .collect();
    Prepared { sections }
}

struct Splat {
    left: i64,
    top: i64,
    view_z: f32,
    ground: f32,
    normal: [u8; 3],
    color: u8,
}

pub fn bake(prepared: &Prepared, visible: &[bool], view: View) -> Frame {
    let ppv = view.pixels_per_voxel.max(1);
    let side = (VOXEL_SIDE_FACTOR * ppv as f32).ceil() as i64;
    let angle = (FACING_ZERO_DEGREES + view.facing as f32 * 360.0 / FACINGS as f32).to_radians();
    let (sin, cos) = angle.sin_cos();
    let turn = |v: [f32; 3]| {
        tilt_point(
            view.ramp,
            [v[0] * cos - v[1] * sin, v[0] * sin + v[1] * cos, v[2]],
        )
    };
    let half = MAX_FRAME_SIZE as i64 / 2;

    let mut splats = Vec::new();
    for (voxels, _) in prepared.sections.iter().zip(visible).filter(|(_, on)| **on) {
        for voxel in voxels {
            let position = turn(voxel.position);
            let [sx, sy, view_z] = project(position, view.yaw, view.pitch);
            let [ground_x, ground_y, _] = position;
            let ground = project([ground_x, ground_y, 0.0], view.yaw, view.pitch)[1] * ppv as f32;
            let left = (sx * ppv as f32).round() as i64 - side / 2;
            let top = (sy * ppv as f32).round() as i64 - side / 2;
            if left + side <= -half || left >= half || top + side <= -half || top >= half {
                continue;
            }
            splats.push(Splat {
                left: left.max(-half),
                top: top.max(-half),
                view_z,
                ground,
                normal: encode_normal(turn(voxel.normal)),
                color: voxel.color,
            });
        }
    }

    let (Some(min_x), Some(min_y)) = (
        splats.iter().map(|s| s.left).min(),
        splats.iter().map(|s| s.top).min(),
    ) else {
        return Frame {
            width: 0,
            height: 0,
            origin: [0, 0],
            color: Vec::new(),
            normal: Vec::new(),
            depth: Vec::new(),
            ground: Vec::new(),
        };
    };
    let right = |s: &Splat| (s.left + side).min(half);
    let bottom = |s: &Splat| (s.top + side).min(half);
    let max_x = splats.iter().map(right).max().unwrap_or(min_x);
    let max_y = splats.iter().map(bottom).max().unwrap_or(min_y);

    let width = (max_x - min_x) as usize;
    let height = (max_y - min_y) as usize;
    let area = width * height;
    let mut color = vec![0u8; area];
    let mut normal = vec![[0u8; 3]; area];
    let mut depth = vec![f32::INFINITY; area];
    let mut ground = vec![0.0f32; area];
    for splat in &splats {
        for y in splat.top..bottom(splat) {
            for x in splat.left..right(splat) {
                let pixel = (y - min_y) as usize * width + (x - min_x) as usize;
                if splat.view_z < depth[pixel] {
                    depth[pixel] = splat.view_z;
                    color[pixel] = splat.color;
                    normal[pixel] = splat.normal;
                    ground[pixel] = splat.ground;
                }
            }
        }
    }
    Frame {
        width: width as u32,
        height: height as u32,
        origin: [-min_x as i32, -min_y as i32],
        color,
        normal,
        depth,
        ground,
    }
}

fn encode_normal(n: [f32; 3]) -> [u8; 3] {
    n.map(|v| ((v + 1.0) * 127.5).round().clamp(0.0, 255.0) as u8)
}
