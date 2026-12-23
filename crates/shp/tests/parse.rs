use shp::test_util::*;
use shp::{FLAG_RLE, ParseErrorKind};

const PIXELS: [u8; 6] = [0, 5, 6, 0, 0, 7];

fn rle(rect: [u16; 4], pixels: &[u8]) -> TestFrame {
    TestFrame {
        rect,
        flags: 3,
        data: Some(rle_frame(pixels, rect[2] as usize)),
    }
}

fn fixture() -> Vec<u8> {
    build_shp([4, 3], &[rle([1, 1, 3, 2], &PIXELS)])
}

fn kind(bytes: &[u8]) -> ParseErrorKind {
    shp::parse(bytes).unwrap_err().kind
}

#[test]
fn parses_rle_frame() {
    let file = shp::parse(&fixture()).unwrap();
    assert_eq!((file.width, file.height), (4, 3));
    let frame = &file.frames[0];
    assert_eq!([frame.x, frame.y, frame.width, frame.height], [1, 1, 3, 2]);
    assert_eq!(frame.flags & FLAG_RLE, FLAG_RLE);
    assert_eq!(frame.radar_color, [10, 20, 30]);
    assert_eq!(frame.pixels, PIXELS);
}

#[test]
fn parses_raw_frame() {
    let bytes = build_shp(
        [2, 2],
        &[TestFrame {
            rect: [0, 0, 2, 2],
            flags: 1,
            data: Some(vec![1, 0, 3, 4]),
        }],
    );
    assert_eq!(shp::parse(&bytes).unwrap().frames[0].pixels, [1, 0, 3, 4]);
}

#[test]
fn zero_offset_is_an_empty_frame() {
    let bytes = build_shp(
        [4, 4],
        &[TestFrame {
            rect: [0, 0, 4, 4],
            flags: 3,
            data: None,
        }],
    );
    let file = shp::parse(&bytes).unwrap();
    assert!(file.frames[0].pixels.is_empty());
    assert_eq!(file.canvas(0).unwrap(), vec![0; 16]);
}

#[test]
fn long_zero_runs_are_split() {
    let mut pixels = vec![0u8; 300];
    pixels.push(9);
    let bytes = build_shp([301, 1], &[rle([0, 0, 301, 1], &pixels)]);
    assert_eq!(shp::parse(&bytes).unwrap().frames[0].pixels, pixels);
}

#[test]
fn canvas_places_the_frame() {
    let file = shp::parse(&fixture()).unwrap();
    #[rustfmt::skip]
    let expected = [
        0, 0, 0, 0,
        0, 0, 5, 6,
        0, 0, 0, 7,
    ];
    assert_eq!(file.canvas(0).unwrap(), expected);
    assert!(file.canvas(1).is_none());
}

#[test]
fn every_truncation_is_an_error() {
    let bytes = fixture();
    for len in 0..bytes.len() {
        assert!(shp::parse(&bytes[..len]).is_err(), "length {len}");
    }
}

#[test]
fn nonzero_first_word_is_not_shp() {
    let mut bytes = fixture();
    bytes[0] = 1;
    assert!(matches!(kind(&bytes), ParseErrorKind::BadMagic));
}

#[test]
fn frame_outside_canvas_is_error() {
    let bytes = build_shp([2, 2], &[rle([1, 0, 2, 1], &[1, 2])]);
    assert!(matches!(kind(&bytes), ParseErrorKind::FrameOutsideCanvas));
}

#[test]
fn line_length_below_two_is_error() {
    let mut bytes = fixture();
    let data = HEADER_SIZE + FRAME_HEADER_SIZE;
    bytes[data..data + 2].copy_from_slice(&1u16.to_le_bytes());
    assert!(matches!(kind(&bytes), ParseErrorKind::BadLineLength));
}

#[test]
fn short_line_ends_transparent() {
    let mut data = rle_line(&[1, 2]);
    data.extend(rle_line(&[]));
    data.extend(rle_line(&[3, 4, 5]));
    let bytes = build_shp(
        [3, 3],
        &[TestFrame {
            rect: [0, 0, 3, 3],
            flags: 3,
            data: Some(data),
        }],
    );
    let pixels = &shp::parse(&bytes).unwrap().frames[0].pixels;
    assert_eq!(pixels, &[1, 2, 0, 0, 0, 0, 3, 4, 5]);
}

#[test]
fn long_line_is_cut_at_the_width() {
    let mut data = rle_line(&[7, 8, 0]);
    data.extend(rle_line(&[5, 0, 0, 1]));
    let bytes = build_shp(
        [2, 2],
        &[TestFrame {
            rect: [0, 0, 2, 2],
            flags: 3,
            data: Some(data),
        }],
    );
    assert_eq!(shp::parse(&bytes).unwrap().frames[0].pixels, [7, 8, 5, 0]);
}

#[test]
fn error_names_field_and_offset() {
    let mut bytes = fixture();
    let at = HEADER_SIZE + FRAME_DATA_OFFSET;
    bytes[at..at + 4].copy_from_slice(&1000u32.to_le_bytes());
    let error = shp::parse(&bytes).unwrap_err();
    assert_eq!((error.field, error.offset), ("line length", 1000));
    assert!(error.to_string().contains("line length"));
}
