//! HVA placement, the file's normals, and which way facings point.

use voxel_bake::*;
use vxl::{Model, Section, Voxel};

const IDENTITY: [[f32; 4]; 3] = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
];

/// A section of `size` whose voxel `[i, j, k]` is centred at `[i, j, k] - offset` (bounds of
/// one unit per voxel).
fn section(size: [u8; 3], offset: [f32; 3], voxels: Vec<Voxel>) -> Section {
    Section {
        name: "T".into(),
        size,
        scale: 1.0,
        transform: IDENTITY,
        bounds_min: [-0.5 - offset[0], -0.5 - offset[1], -0.5 - offset[2]],
        bounds_max: [
            f32::from(size[0]) - 0.5 - offset[0],
            f32::from(size[1]) - 0.5 - offset[1],
            f32::from(size[2]) - 0.5 - offset[2],
        ],
        normals_mode: 2,
        voxels,
    }
}

fn model(sections: Vec<Section>) -> Model {
    Model {
        remap: (16, 31),
        palette: [[0; 3]; 256],
        has_palette: false,
        sections,
    }
}

fn voxel(pos: [u8; 3], normal: u8) -> Voxel {
    Voxel {
        pos,
        color: 5,
        normal,
    }
}

fn view(facing: u8) -> View {
    View {
        yaw: GAME_YAW,
        pitch: GAME_PITCH,
        facing,
        pixels_per_voxel: 1,
    }
}

fn hva(translation_x: f32, sections: usize) -> hva::Hva {
    let mut matrix = IDENTITY;
    matrix[0][3] = translation_x;
    hva::Hva {
        name: "T".into(),
        sections: (0..sections).map(|i| format!("S{i}")).collect(),
        frames: vec![vec![matrix; sections]],
    }
}

/// The centre of the drawn pixels relative to the frame's origin.
fn offset_of_drawn(frame: &Frame) -> [f32; 2] {
    let (mut x, mut y, mut n) = (0.0, 0.0, 0.0);
    for py in 0..frame.height {
        for px in 0..frame.width {
            if frame.color[(py * frame.width + px) as usize] != 0 {
                x += px as f32 + 0.5;
                y += py as f32 + 0.5;
                n += 1.0;
            }
        }
    }
    [
        x / n - frame.origin[0] as f32,
        y / n - frame.origin[1] as f32,
    ]
}

fn decoded_normal(frame: &Frame, pixel: usize) -> [f32; 3] {
    frame.normal[pixel].map(|v| f32::from(v) / 127.5 - 1.0)
}

fn first_drawn(frame: &Frame) -> usize {
    frame
        .color
        .iter()
        .position(|&c| c != 0)
        .expect("a drawn pixel")
}

#[test]
fn hva_matrix_replaces_the_tailer_transform_scaled_by_the_section() {
    let mut s = section([1, 1, 1], [0.0; 3], vec![voxel([0, 0, 0], 0)]);
    s.scale = 0.5;
    s.transform[0][3] = 99.0;
    let placed = section_transform(&s, Some(&hva(10.0, 1)), 0);
    assert_eq!(placed[0][3], 5.0);
    assert_eq!(placed[1][3], 0.0);
}

#[test]
fn missing_hva_section_keeps_the_tailer_transform() {
    let mut s = section([1, 1, 1], [0.0; 3], vec![voxel([0, 0, 0], 0)]);
    s.transform[0][3] = 7.0;
    assert_eq!(section_transform(&s, Some(&hva(10.0, 0)), 0), s.transform);
    assert_eq!(section_transform(&s, None, 0), s.transform);
}

#[test]
fn hva_moves_the_baked_voxel() {
    let m = model(vec![section(
        [1, 1, 1],
        [0.0; 3],
        vec![voxel([0, 0, 0], 0)],
    )]);
    let still = bake(&prepare_with(&m, None, Normals::Shape), &[true], view(0));
    let moved = bake(
        &prepare_with(&m, Some(&hva(20.0, 1)), Normals::Shape),
        &[true],
        view(0),
    );
    let (a, b) = (offset_of_drawn(&still), offset_of_drawn(&moved));
    // 20 units along +X, which points up at facing 0, rise 20 · sin(30°) = 10 rows.
    assert!((a[1] - b[1] - 10.0).abs() < 1.0, "{a:?} {b:?}");
}

#[test]
fn file_normals_follow_the_mode() {
    assert_eq!(file_normal(2, 0), Some([0.671214, 0.198492, -0.714194]));
    assert_eq!(file_normal(4, 0), Some([0.526578, -0.359621, -0.770317]));
    assert_eq!(file_normal(3, 0), None);
    assert_eq!(file_normal(2, 36), None);
    assert_eq!(file_normal(4, 255), None);
}

/// TS normal 12 points mostly sideways and slightly down; a lone voxel's shape normal is up.
const SIDEWAYS_DOWN: u8 = 12;

#[test]
fn file_normals_are_used_when_asked() {
    let m = model(vec![section(
        [1, 1, 1],
        [0.0; 3],
        vec![voxel([0, 0, 0], SIDEWAYS_DOWN)],
    )]);
    let frame = bake(&prepare_with(&m, None, Normals::File), &[true], view(0));
    let n = decoded_normal(&frame, first_drawn(&frame));
    assert!(n[2] < 0.0, "{n:?}");
}

#[test]
fn unknown_normal_falls_back_to_the_shape_normal() {
    let m = model(vec![section(
        [1, 1, 1],
        [0.0; 3],
        vec![voxel([0, 0, 0], 200)],
    )]);
    let frame = bake(&prepare_with(&m, None, Normals::File), &[true], view(0));
    let n = decoded_normal(&frame, first_drawn(&frame));
    assert!(n[2] > 0.9, "{n:?}");
}

#[test]
fn prepare_still_uses_shape_normals() {
    let m = model(vec![section(
        [1, 1, 1],
        [0.0; 3],
        vec![voxel([0, 0, 0], SIDEWAYS_DOWN)],
    )]);
    let frame = bake(&prepare(&m), &[true], view(0));
    let n = decoded_normal(&frame, first_drawn(&frame));
    assert!(n[2] > 0.9, "{n:?}");
}

/// A thin model whose only voxel sits far along +X, the nose.
fn nose() -> Model {
    model(vec![section(
        [1, 1, 1],
        [-12.0, 0.0, 0.0],
        vec![voxel([0, 0, 0], 0)],
    )])
}

/// The facing whose nose points up-right on screen, the game's north.
const NORTH: u8 = FACINGS / 8;

fn nose_on_screen(facing: u8) -> [f32; 2] {
    let frame = bake(&prepare(&nose()), &[true], view(facing));
    offset_of_drawn(&frame)
}

#[test]
fn facings_turn_the_nose_clockwise() {
    let quarter = FACINGS / 4;
    let north = nose_on_screen(NORTH);
    assert!(north[0] > 0.0 && north[1] < 0.0, "north {north:?}");
    let east = nose_on_screen(NORTH + quarter);
    assert!(east[0] > 0.0 && east[1] > 0.0, "east {east:?}");
    let south = nose_on_screen(NORTH + 2 * quarter);
    assert!(south[0] < 0.0 && south[1] > 0.0, "south {south:?}");
    let west = nose_on_screen(NORTH + 3 * quarter);
    assert!(west[0] < 0.0 && west[1] < 0.0, "west {west:?}");
    let right = nose_on_screen(quarter);
    assert!(right[0] > 0.0 && right[1].abs() < 1.5, "right {right:?}");
}

#[test]
fn model_left_is_on_the_left_of_its_nose() {
    // VXL models are right-handed: +X forward, +Y left, +Z up (as WorldAlteringEditor draws
    // them). Facing north (nose up-right on screen), the left side points up-left.
    let left = model(vec![section(
        [1, 1, 1],
        [0.0, -12.0, 0.0],
        vec![voxel([0, 0, 0], 0)],
    )]);
    let frame = bake(&prepare(&left), &[true], view(NORTH));
    let at = offset_of_drawn(&frame);
    assert!(at[0] < 0.0 && at[1] < 0.0, "left side at {at:?}");
}
