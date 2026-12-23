//! Baking for the game: HVA placement, the file's normals, ground rows, ramp tilt, map facings.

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

fn view(facing: u8, ramp: u8) -> View {
    View {
        yaw: GAME_YAW,
        pitch: GAME_PITCH,
        facing,
        pixels_per_voxel: 1,
        ramp,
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
    let still = bake(&prepare_with(&m, None, Normals::Shape), &[true], view(0, 0));
    let moved = bake(
        &prepare_with(&m, Some(&hva(20.0, 1)), Normals::Shape),
        &[true],
        view(0, 0),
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
    let frame = bake(&prepare_with(&m, None, Normals::File), &[true], view(0, 0));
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
    let frame = bake(&prepare_with(&m, None, Normals::File), &[true], view(0, 0));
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
    let frame = bake(&prepare(&m), &[true], view(0, 0));
    let n = decoded_normal(&frame, first_drawn(&frame));
    assert!(n[2] > 0.9, "{n:?}");
}

/// A column of `height` voxels standing at model `[x, y]`.
fn column(x: f32, y: f32, height: u8) -> Model {
    let voxels = (0..height).map(|z| voxel([0, 0, z], 0)).collect();
    model(vec![section([1, 1, height], [-x, -y, 0.0], voxels)])
}

/// The ground value of the drawn pixels, top-most and bottom-most.
fn ground_at_ends(frame: &Frame) -> (f32, f32) {
    let drawn: Vec<usize> = (0..frame.color.len())
        .filter(|&i| frame.color[i] != 0)
        .collect();
    (
        frame.ground[*drawn.first().unwrap()],
        frame.ground[*drawn.last().unwrap()],
    )
}

#[test]
fn ground_is_the_same_up_a_column() {
    let frame = bake(&prepare(&column(3.0, 2.0, 12)), &[true], view(0, 0));
    let (top, bottom) = ground_at_ends(&frame);
    assert!((top - bottom).abs() < 0.01, "{top} {bottom}");
}

#[test]
fn ground_of_the_origin_column_is_zero_and_grows_towards_the_viewer() {
    let at_origin = bake(&prepare(&column(0.0, 0.0, 3)), &[true], view(0, 0));
    let (top, _) = ground_at_ends(&at_origin);
    assert!(top.abs() < 0.01, "{top}");
    // A one-voxel column sits on its ground point, so its ground value is its own row: the
    // column lower on screen has the larger value.
    let a = bake(&prepare(&column(6.0, 0.0, 1)), &[true], view(0, 0));
    let b = bake(&prepare(&column(-6.0, 0.0, 1)), &[true], view(0, 0));
    let (ga, _) = ground_at_ends(&a);
    let (gb, _) = ground_at_ends(&b);
    let (ya, yb) = (offset_of_drawn(&a)[1], offset_of_drawn(&b)[1]);
    assert_eq!(ga > gb, ya > yb, "ground {ga} {gb}, rows {ya} {yb}");
    assert!((ga - ya).abs() < 1.5 && (gb - yb).abs() < 1.5);
}

#[test]
fn ground_is_zero_on_empty_pixels() {
    let frame = bake(&prepare(&column(4.0, 4.0, 1)), &[true], view(0, 0));
    for (i, &c) in frame.color.iter().enumerate() {
        if c == 0 {
            assert_eq!(frame.ground[i], 0.0);
        }
    }
    assert_eq!(frame.ground.len(), frame.color.len());
}

const SLOPE: f32 = 27.5;

#[test]
fn ramps_1_to_16_tilt_and_the_rest_are_level() {
    for ramp in 0..=20u8 {
        let axis = ramp_axis(ramp);
        assert_eq!(axis.is_some(), (1..=16).contains(&ramp), "ramp {ramp}");
    }
    let p = [3.0, -4.0, 2.0];
    assert_eq!(tilt_point(0, p), p);
    assert_eq!(tilt_point(17, p), p);
}

#[test]
fn tilt_keeps_distance_and_lifts_points_off_the_axis() {
    for ramp in 1..=16u8 {
        let [ax, ay] = ramp_axis(ramp).unwrap();
        let off_axis = [-ay * 10.0, ax * 10.0, 0.0];
        let on_axis = [ax * 10.0, ay * 10.0, 0.0];
        let tilted = tilt_point(ramp, off_axis);
        let length = tilted.iter().map(|v| v * v).sum::<f32>().sqrt();
        assert!((length - 10.0).abs() < 0.01, "ramp {ramp}");
        assert!(
            (tilted[2].abs() - 10.0 * SLOPE.to_radians().sin()).abs() < 0.01,
            "ramp {ramp}: {tilted:?}"
        );
        let still = tilt_point(ramp, on_axis);
        assert!((0..3).all(|i| (still[i] - on_axis[i]).abs() < 0.01));
    }
}

#[test]
fn the_uphill_side_rises() {
    // On a map hill, ramp 1 lies on the west edge, its ground rising towards cell +x; ramp 2 on
    // the north edge rises towards +y, ramp 3 towards −x, ramp 4 towards −y. Cell +x is world +X
    // and cell +y is world +Y in the bake's world space (screen down-right and down-left).
    let uphill = [
        (1, [10.0, 0.0, 0.0]),
        (2, [0.0, 10.0, 0.0]),
        (3, [-10.0, 0.0, 0.0]),
        (4, [0.0, -10.0, 0.0]),
    ];
    for (ramp, point) in uphill {
        let tilted = tilt_point(ramp, point);
        assert!(tilted[2] > 1.0, "ramp {ramp}: {tilted:?}");
    }
}

#[test]
fn a_ramp_changes_the_baked_frame() {
    let long = model(vec![section(
        [8, 8, 1],
        [3.5, 3.5, 0.0],
        (0..64).map(|i| voxel([i % 8, i / 8, 0], 0)).collect(),
    )]);
    let prepared = prepare(&long);
    let level = bake(&prepared, &[true], view(0, 0));
    let tilted = bake(&prepared, &[true], view(0, 1));
    let steep_double = bake(&prepared, &[true], view(0, 18));
    assert_ne!(level, tilted);
    assert_eq!(level, steep_double);
}

/// A thin model whose only voxel sits far along +X, the nose.
fn nose() -> Model {
    model(vec![section(
        [1, 1, 1],
        [-12.0, 0.0, 0.0],
        vec![voxel([0, 0, 0], 0)],
    )])
}

fn nose_on_screen(map_facing: u8) -> [f32; 2] {
    let frame = bake(&prepare(&nose()), &[true], view(bake_facing(map_facing), 0));
    offset_of_drawn(&frame)
}

#[test]
fn map_facings_point_the_nose_like_the_game() {
    let north = nose_on_screen(0);
    assert!(north[0] > 0.0 && north[1] < 0.0, "north {north:?}");
    let east = nose_on_screen(64);
    assert!(east[0] > 0.0 && east[1] > 0.0, "east {east:?}");
    let south = nose_on_screen(128);
    assert!(south[0] < 0.0 && south[1] > 0.0, "south {south:?}");
    let west = nose_on_screen(192);
    assert!(west[0] < 0.0 && west[1] < 0.0, "west {west:?}");
    let right = nose_on_screen(32);
    assert!(right[0] > 0.0 && right[1].abs() < 1.5, "32 {right:?}");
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
    let frame = bake(&prepare(&left), &[true], view(bake_facing(0), 0));
    let at = offset_of_drawn(&frame);
    assert!(at[0] < 0.0 && at[1] < 0.0, "left side at {at:?}");
}

#[test]
fn map_facings_wrap() {
    assert_eq!(bake_facing(255), bake_facing(0));
    assert!((0..=255u8).all(|f| bake_facing(f) < FACINGS));
}
