use std::f32::consts::FRAC_PI_2;
use voxel_bake::*;
use vxl::{Model, Section, Voxel};

const IDENTITY: [[f32; 4]; 3] = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
];

fn section(size: [u8; 3], min: [f32; 3], max: [f32; 3], voxels: Vec<Voxel>) -> Section {
    Section {
        name: "T".into(),
        size,
        scale: 1.0,
        transform: IDENTITY,
        bounds_min: min,
        bounds_max: max,
        normals_mode: 4,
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

fn voxel(pos: [u8; 3], color: u8) -> Voxel {
    Voxel {
        pos,
        color,
        normal: 0,
    }
}

fn solid_section(n: u8) -> Section {
    let mut voxels = Vec::new();
    for z in 0..n {
        for y in 0..n {
            for x in 0..n {
                voxels.push(voxel([x, y, z], 5));
            }
        }
    }
    let half = n as f32 / 2.0;
    section([n; 3], [-half, -half, 0.0], [half, half, n as f32], voxels)
}

fn view() -> View {
    View {
        yaw: GAME_YAW,
        pitch: GAME_PITCH,
        facing: 0,
        pixels_per_voxel: 2,
        ramp: 0,
    }
}

fn centroid(frame: &Frame) -> [f32; 2] {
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
    [x / n, y / n]
}

fn pixel_at_origin<T: Copy>(frame: &Frame, layer: &[T]) -> T {
    layer[(frame.origin[1] as u32 * frame.width + frame.origin[0] as u32) as usize]
}

#[test]
fn game_projection_is_2_to_1() {
    let a = project([1.0, 0.0, 0.0], GAME_YAW, GAME_PITCH);
    assert!((a[0] / a[1] - 2.0).abs() < 1e-4);
}

#[test]
fn plus_x_goes_right_down() {
    let a = project([1.0, 0.0, 0.0], GAME_YAW, GAME_PITCH);
    assert!(a[0] > 0.0 && a[1] > 0.0);
}

#[test]
fn plus_y_goes_left_down() {
    let a = project([0.0, 1.0, 0.0], GAME_YAW, GAME_PITCH);
    assert!(a[0] < 0.0 && a[1] > 0.0);
}

#[test]
fn higher_is_closer() {
    let a = project([0.0, 0.0, 1.0], GAME_YAW, GAME_PITCH);
    assert!(a[2] < 0.0 && a[1] < 0.0);
}

fn nose_model() -> Model {
    model(vec![section(
        [4, 1, 1],
        [-2.0, -0.5, -0.5],
        [2.0, 0.5, 0.5],
        vec![voxel([3, 0, 0], 5)],
    )])
}

#[test]
fn facing_0_points_up() {
    let zoomed = View {
        pixels_per_voxel: 8,
        ..view()
    };
    let frame = bake(&prepare(&nose_model()), &[true], zoomed);
    let center = centroid(&frame);
    assert!(center[1] < frame.origin[1] as f32 - 1.0);
    assert!((center[0] - frame.origin[0] as f32).abs() < 1.5);
}

#[test]
fn facing_8_points_right() {
    let zoomed = View {
        facing: 8,
        pixels_per_voxel: 8,
        ..view()
    };
    let frame = bake(&prepare(&nose_model()), &[true], zoomed);
    let center = centroid(&frame);
    assert!(center[0] > frame.origin[0] as f32 + 1.0);
    assert!((center[1] - frame.origin[1] as f32).abs() < 1.5);
}

#[test]
fn voxel_center_uses_bounds() {
    let section = section([2, 1, 1], [0.0, 0.0, 0.0], [4.0, 1.0, 1.0], vec![]);
    // World y is model y flipped: models are right-handed, the bake's world is not.
    assert_eq!(voxel_center(&section, [1, 0, 0]), [3.0, -0.5, 0.5]);
}

#[test]
fn voxel_center_applies_matrix() {
    let mut section = section([2, 1, 1], [0.0, 0.0, 0.0], [4.0, 1.0, 1.0], vec![]);
    section.transform[0][3] = 10.0;
    assert_eq!(voxel_center(&section, [1, 0, 0])[0], 13.0);
}

#[test]
fn solid_cube_has_no_holes() {
    let prepared = prepare(&model(vec![solid_section(8)]));
    for facing in 0..FACINGS {
        let frame = bake(&prepared, &[true], View { facing, ..view() });
        for row in frame.color.chunks(frame.width as usize) {
            let first = row.iter().position(|c| *c != 0);
            let last = row.iter().rposition(|c| *c != 0);
            if let (Some(first), Some(last)) = (first, last) {
                assert!(row[first..=last].iter().all(|c| *c != 0), "facing {facing}");
            }
        }
    }
}

fn top_view() -> View {
    View {
        pitch: FRAC_PI_2,
        ..view()
    }
}

#[test]
fn nearest_voxel_wins_depth() {
    let m = model(vec![section(
        [1, 1, 3],
        [-0.5, -0.5, 0.0],
        [0.5, 0.5, 3.0],
        vec![voxel([0, 0, 0], 5), voxel([0, 0, 2], 9)],
    )]);
    let frame = bake(&prepare(&m), &[true], top_view());
    assert_eq!(pixel_at_origin(&frame, &frame.color), 9);
    assert!(pixel_at_origin(&frame, &frame.depth) < 0.0);
}

#[test]
fn face_normal_points_outwards() {
    let section = solid_section(5);
    let normals = voxel_normals(&section);
    let index = section
        .voxels
        .iter()
        .position(|v| v.pos == [4, 2, 2])
        .unwrap();
    assert!(normals[index][0] > 0.9);
}

#[test]
fn enclosed_voxel_has_up_normal() {
    let section = solid_section(3);
    let normals = voxel_normals(&section);
    let index = section
        .voxels
        .iter()
        .position(|v| v.pos == [1, 1, 1])
        .unwrap();
    assert_eq!(normals[index], [0.0, 0.0, 1.0]);
}

#[test]
fn frame_normal_encodes_world_up() {
    let frame = bake(
        &prepare(&model(vec![solid_section(5)])),
        &[true],
        top_view(),
    );
    let normal = pixel_at_origin(&frame, &frame.normal);
    assert!(normal[2] > 240);
}

#[test]
fn empty_model_gives_empty_frame() {
    let frame = bake(&prepare(&model(vec![])), &[], view());
    assert_eq!((frame.width, frame.height), (0, 0));
    assert!(frame.color.is_empty());
}

#[test]
fn hidden_sections_give_empty_frame() {
    let frame = bake(&prepare(&model(vec![solid_section(3)])), &[false], view());
    assert_eq!((frame.width, frame.height), (0, 0));
}

#[test]
fn huge_bounds_are_clipped() {
    let m = model(vec![section(
        [3, 1, 1],
        [-1e7, -1e7, -1e7],
        [1e7, 1e7, 1e7],
        vec![
            voxel([0, 0, 0], 5),
            voxel([1, 0, 0], 5),
            voxel([2, 0, 0], 5),
        ],
    )]);
    let frame = bake(&prepare(&m), &[true], view());
    assert!(frame.width <= MAX_FRAME_SIZE && frame.height <= MAX_FRAME_SIZE);
    assert_eq!(frame.color.len(), (frame.width * frame.height) as usize);
}

#[test]
fn layers_have_matching_lengths() {
    let frame = bake(&prepare(&model(vec![solid_section(4)])), &[true], view());
    let area = (frame.width * frame.height) as usize;
    assert_eq!(
        (frame.color.len(), frame.normal.len(), frame.depth.len()),
        (area, area, area)
    );
}
