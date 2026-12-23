use vxl::ParseErrorKind;
use vxl::test_util::*;

fn fixture() -> Vec<u8> {
    build_vxl([2, 2, 4], &[(1, vec![(2, vec![(25, 7)]), (1, vec![])])])
}

fn tailer(bytes: &[u8]) -> usize {
    bytes.len() - TAILER_SIZE
}

fn kind(bytes: &[u8]) -> ParseErrorKind {
    vxl::parse(bytes).unwrap_err().kind
}

#[test]
fn parses_single_voxel() {
    let model = vxl::parse(&fixture()).unwrap();
    let section = &model.sections[0];
    assert_eq!(model.remap, (16, 31));
    assert_eq!(section.name, "TEST");
    assert_eq!(section.size, [2, 2, 4]);
    assert_eq!(section.normals_mode, 4);
    assert_eq!(section.voxels.len(), 1);
    assert_eq!(section.voxels[0].pos, [1, 0, 2]);
    assert_eq!((section.voxels[0].color, section.voxels[0].normal), (25, 7));
}

#[test]
fn column_index_maps_to_x_and_y() {
    let bytes = build_vxl([3, 2, 1], &[(4, vec![(0, vec![(9, 1)])])]);
    let model = vxl::parse(&bytes).unwrap();
    assert_eq!(model.sections[0].voxels[0].pos, [1, 1, 0]);
}

#[test]
fn reads_tailer_values() {
    let model = vxl::parse(&fixture()).unwrap();
    let section = &model.sections[0];
    assert_eq!(section.scale, 1.0 / 12.0);
    assert_eq!(section.transform[1][1], 1.0);
    assert_eq!(section.bounds_min, [-1.0, -1.0, 0.0]);
    assert_eq!(section.bounds_max, [1.0, 1.0, 4.0]);
}

#[test]
fn every_truncation_is_an_error() {
    let bytes = fixture();
    for len in 0..bytes.len() {
        assert!(vxl::parse(&bytes[..len]).is_err(), "length {len}");
    }
}

#[test]
fn a_palette_of_one_colour_is_no_palette() {
    assert!(!vxl::parse(&fixture()).unwrap().has_palette);
}

#[test]
fn a_palette_with_colours_is_a_palette() {
    let mut bytes = fixture();
    bytes[PALETTE_OFFSET + 3..PALETTE_OFFSET + 6].copy_from_slice(&[10, 20, 30]);
    let model = vxl::parse(&bytes).unwrap();
    assert!(model.has_palette);
    assert_eq!(model.palette[1], [10, 20, 30]);
}

#[test]
fn a_palette_count_of_zero_is_no_palette() {
    let mut bytes = fixture();
    bytes[PALETTE_OFFSET + 3] = 10;
    bytes[PALETTE_COUNT_OFFSET..PALETTE_COUNT_OFFSET + 4].copy_from_slice(&0u32.to_le_bytes());
    assert!(!vxl::parse(&bytes).unwrap().has_palette);
}

#[test]
fn bad_magic() {
    let mut bytes = fixture();
    bytes[0] = b'X';
    assert!(matches!(kind(&bytes), ParseErrorKind::BadMagic));
}

#[test]
fn section_tailer_count_mismatch() {
    let mut bytes = fixture();
    bytes[TAILER_COUNT_OFFSET] = 2;
    assert!(matches!(kind(&bytes), ParseErrorKind::CountMismatch));
}

#[test]
fn column_taller_than_z_is_error() {
    let bytes = build_vxl([1, 1, 2], &[(0, vec![(1, vec![(1, 1), (2, 2)])])]);
    assert!(matches!(kind(&bytes), ParseErrorKind::ColumnOverflow));
}

#[test]
fn repeated_count_must_match() {
    let mut bytes = build_vxl([1, 1, 1], &[(0, vec![(0, vec![(1, 1)])])]);
    let last = tailer(&bytes) - 1;
    bytes[last] = 9;
    assert!(matches!(kind(&bytes), ParseErrorKind::SpanMismatch));
}

#[test]
fn nan_bounds_rejected() {
    let mut bytes = fixture();
    let at = tailer(&bytes) + TAILER_BOUNDS_OFFSET;
    bytes[at..at + 4].copy_from_slice(&f32::NAN.to_le_bytes());
    assert!(matches!(kind(&bytes), ParseErrorKind::NonFiniteBounds));
}

#[test]
fn infinite_scale_rejected() {
    let mut bytes = fixture();
    let at = tailer(&bytes) + TAILER_SCALE_OFFSET;
    bytes[at..at + 4].copy_from_slice(&f32::INFINITY.to_le_bytes());
    assert!(matches!(kind(&bytes), ParseErrorKind::NonFiniteBounds));
}

#[test]
fn nan_matrix_rejected() {
    let mut bytes = fixture();
    let at = tailer(&bytes) + TAILER_MATRIX_OFFSET;
    bytes[at..at + 4].copy_from_slice(&f32::NAN.to_le_bytes());
    assert!(matches!(kind(&bytes), ParseErrorKind::NonFiniteBounds));
}

#[test]
fn huge_section_count_does_not_allocate() {
    let mut bytes = fixture();
    bytes[SECTION_COUNT_OFFSET..SECTION_COUNT_OFFSET + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    bytes[TAILER_COUNT_OFFSET..TAILER_COUNT_OFFSET + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(kind(&bytes), ParseErrorKind::Truncated));
}

#[test]
fn error_names_field_and_offset() {
    let error = vxl::parse(&fixture()[..10]).unwrap_err();
    assert_eq!(error.field, "magic");
    assert_eq!(error.offset, 0);
    assert!(error.to_string().contains("magic"));
}
