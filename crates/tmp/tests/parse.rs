use tmp::test_util::*;
use tmp::{CELL_WIDTH, Extra, ParseErrorKind};

const WIDTH: usize = CELL_WIDTH as usize;

fn full_tile() -> TestTile {
    TestTile {
        x: -30,
        y: 15,
        height: 2,
        terrain_type: 0,
        ramp_type: 0,
        radar: [[0; 3]; 2],
        fill: 7,
        z: Some(12),
        extra: Some(TestExtra {
            x: 5,
            y: -4,
            width: 3,
            height: 2,
            fill: 9,
            z: Some(20),
        }),
    }
}

#[test]
fn radar_colours_are_read() {
    let tile = TestTile {
        radar: [[1, 2, 3], [4, 5, 6]],
        ..TestTile::plain(7)
    };
    let file = tmp::parse(&build_tmp([1, 1], &[Some(tile)])).unwrap();
    let tile = file.blocks[0].as_ref().unwrap();
    assert_eq!(tile.radar_left, [1, 2, 3]);
    assert_eq!(tile.radar_right, [4, 5, 6]);
}

#[test]
fn land_and_ramp_are_read() {
    let tile = TestTile {
        terrain_type: 9,
        ramp_type: 3,
        ..TestTile::plain(7)
    };
    let file = tmp::parse(&build_tmp([1, 1], &[Some(tile)])).unwrap();
    let tile = file.blocks[0].as_ref().unwrap();
    assert_eq!((tile.terrain_type, tile.ramp_type), (9, 3));
}

#[test]
fn reads_header_and_blocks() {
    let file = tmp::parse(&build_tmp([2, 1], &[Some(full_tile()), None])).unwrap();
    assert_eq!((file.blocks_x, file.blocks_y), (2, 1));
    assert_eq!(file.blocks.len(), 2);
    assert!(file.blocks[1].is_none());
    let tile = file.blocks[0].as_ref().unwrap();
    assert_eq!((tile.x, tile.y, tile.height), (-30, 15, 2));
}

#[test]
fn diamond_rows_are_centred() {
    let file = tmp::parse(&build_tmp([1, 1], &[Some(TestTile::plain(7))])).unwrap();
    let diamond = &file.blocks[0].as_ref().unwrap().diamond;
    assert_eq!(diamond.len(), WIDTH * 30);
    // Row 0 is 4 pixels wide, row 14 is 60, row 28 is 4 again and row 29 is empty.
    assert_eq!(diamond[28], 7);
    assert_eq!(diamond[27], 0);
    assert_eq!(diamond[31], 7);
    assert_eq!(diamond[32], 0);
    assert_eq!(diamond[14 * WIDTH], 7);
    assert_eq!(diamond[28 * WIDTH + 28], 7);
    assert_eq!(diamond[29 * WIDTH + 30], 0);
    assert_eq!(diamond.iter().filter(|&&p| p == 7).count(), 900);
}

#[test]
fn z_is_read_when_flagged_and_zero_otherwise() {
    let with_z = tmp::parse(&build_tmp([1, 1], &[Some(full_tile())])).unwrap();
    let tile = with_z.blocks[0].as_ref().unwrap();
    assert_eq!(tile.diamond_z[28], 12);
    assert_eq!(tile.diamond_z[0], 0);
    let without = tmp::parse(&build_tmp([1, 1], &[Some(TestTile::plain(7))])).unwrap();
    let tile = without.blocks[0].as_ref().unwrap();
    assert!(tile.diamond_z.iter().all(|&z| z == 0));
    assert_eq!(tile.diamond_z.len(), WIDTH * 30);
}

#[test]
fn extra_is_read_when_flagged() {
    let file = tmp::parse(&build_tmp([1, 1], &[Some(full_tile())])).unwrap();
    let extra = file.blocks[0].as_ref().unwrap().extra.clone().unwrap();
    assert_eq!(
        extra,
        Extra {
            x: 5,
            y: -4,
            width: 3,
            height: 2,
            pixels: vec![9; 6],
            z: vec![20; 6],
        }
    );
}

#[test]
fn extra_without_z_data_has_zero_z() {
    let mut tile = full_tile();
    tile.z = None;
    let file = tmp::parse(&build_tmp([1, 1], &[Some(tile)])).unwrap();
    let extra = file.blocks[0].as_ref().unwrap().extra.clone().unwrap();
    assert_eq!(extra.z, vec![0; 6]);
}

#[test]
fn fill_bytes_without_extra_are_ignored() {
    let file = tmp::parse(&build_tmp([1, 1], &[Some(TestTile::plain(7))])).unwrap();
    assert!(file.blocks[0].as_ref().unwrap().extra.is_none());
}

#[test]
fn shp_sized_file_is_not_a_tile() {
    let bytes = build_tmp_sized([1, 1], [48, 48], &[Some(TestTile::plain(7))]);
    assert_eq!(
        tmp::parse(&bytes).unwrap_err().kind,
        ParseErrorKind::NotTileSize
    );
}

#[test]
fn every_truncation_is_an_error() {
    let full = build_tmp([2, 1], &[None, Some(full_tile())]);
    assert!(tmp::parse(&full).is_ok());
    for len in 0..full.len() {
        assert!(tmp::parse(&full[..len]).is_err(), "length {len}");
    }
}

#[test]
fn huge_block_count_is_too_large() {
    let mut bytes = Vec::new();
    for value in [10_000u32, 10_000, 60, 30] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    assert_eq!(
        tmp::parse(&bytes).unwrap_err().kind,
        ParseErrorKind::TooLarge
    );
}

#[test]
fn blocks_sharing_one_tile_cannot_multiply_memory() {
    // A small file whose many block offsets all point at the same tile would otherwise
    // allocate a full copy of that tile per block.
    let one = build_tmp([1, 1], &[Some(full_tile())]);
    let tile_offset = u32::from_le_bytes([one[16], one[17], one[18], one[19]]);
    let blocks = 4096u32;
    let mut bytes = Vec::new();
    for value in [blocks, 1, 60, 30] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    let shift = 4 * (blocks - 1);
    for _ in 0..blocks {
        bytes.extend_from_slice(&(tile_offset + shift).to_le_bytes());
    }
    bytes.extend_from_slice(&one[20..]);
    assert_eq!(
        tmp::parse(&bytes).unwrap_err().kind,
        ParseErrorKind::TooLarge
    );
}

#[test]
fn huge_extra_is_too_large() {
    // Patch the extra's width and height in the header of a small file: the file header and
    // one block offset come first, then the tile header with the sizes at +28 and +32.
    let mut bytes = build_tmp([1, 1], &[Some(full_tile())]);
    let tile_start = 20;
    bytes[tile_start + 28..tile_start + 32].copy_from_slice(&(1u32 << 16).to_le_bytes());
    bytes[tile_start + 32..tile_start + 36].copy_from_slice(&(1u32 << 16).to_le_bytes());
    assert_eq!(
        tmp::parse(&bytes).unwrap_err().kind,
        ParseErrorKind::TooLarge
    );
}
