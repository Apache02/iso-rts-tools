use mapfile::lcw::{LcwErrorKind, decompress};

#[test]
fn literal_then_end() {
    assert_eq!(
        decompress(&[0x83, 1, 2, 3, 0x80], 3).unwrap(),
        vec![1, 2, 3]
    );
}

#[test]
fn end_of_input_ends_the_stream() {
    assert_eq!(decompress(&[0x82, 1, 2], 2).unwrap(), vec![1, 2]);
}

#[test]
fn fill() {
    assert_eq!(decompress(&[0xFE, 5, 0, 7, 0x80], 5).unwrap(), vec![7; 5]);
}

#[test]
fn relative_copy_may_overlap() {
    // "ab", then 3 bytes from 2 back: a b a b a.
    let src = [0x82, b'a', b'b', 0x00, 0x02, 0x80];
    assert_eq!(decompress(&src, 5).unwrap(), b"ababa");
}

#[test]
fn short_absolute_copy() {
    // "abcd", then 3 bytes from position 1.
    let src = [0x84, b'a', b'b', b'c', b'd', 0xC0, 1, 0, 0x80];
    assert_eq!(decompress(&src, 7).unwrap(), b"abcdbcd");
}

#[test]
fn long_absolute_copy_may_overlap() {
    let src = [0x82, b'a', b'b', 0xFF, 4, 0, 0, 0, 0x80];
    assert_eq!(decompress(&src, 6).unwrap(), b"ababab");
}

#[test]
fn truncated_literal_is_an_error() {
    let error = decompress(&[0x83, 1, 2], 3).unwrap_err();
    assert_eq!(error.kind, LcwErrorKind::Truncated);
}

#[test]
fn truncated_command_is_an_error() {
    for src in [
        &[0xFE, 5][..],
        &[0xFF, 1, 0, 0][..],
        &[0xC0, 1][..],
        &[0x00][..],
    ] {
        let error = decompress(src, 8).unwrap_err();
        assert_eq!(error.kind, LcwErrorKind::Truncated, "{src:?}");
    }
}

#[test]
fn reference_before_the_start_is_an_error() {
    let too_far = decompress(&[0x81, 1, 0x00, 0x02, 0x80], 4).unwrap_err();
    assert_eq!(too_far.kind, LcwErrorKind::BadReference);
    let zero = decompress(&[0x81, 1, 0x00, 0x00, 0x80], 4).unwrap_err();
    assert_eq!(zero.kind, LcwErrorKind::BadReference);
}

#[test]
fn absolute_reference_past_the_end_is_an_error() {
    let error = decompress(&[0x81, 1, 0xC0, 1, 0, 0x80], 4).unwrap_err();
    assert_eq!(error.kind, LcwErrorKind::BadReference);
}

#[test]
fn output_past_the_length_is_an_error() {
    let error = decompress(&[0xFE, 9, 0, 7, 0x80], 4).unwrap_err();
    assert_eq!(error.kind, LcwErrorKind::OutputOverrun);
}

#[test]
fn short_output_is_an_error() {
    let error = decompress(&[0x81, 1, 0x80], 4).unwrap_err();
    assert_eq!(error.kind, LcwErrorKind::LengthMismatch);
}

#[test]
fn every_truncation_is_an_error_not_a_panic() {
    let src = [
        0x82, 1, 2, 0xFE, 3, 0, 9, 0x00, 0x02, 0xC0, 0, 0, 0xFF, 2, 0, 1, 0, 0x80,
    ];
    let full = decompress(&src, 13).unwrap();
    assert_eq!(full.len(), 13);
    for cut in 0..src.len() - 1 {
        assert!(decompress(&src[..cut], 13).is_err(), "cut at {cut}");
    }
}

#[test]
fn error_names_the_offset() {
    let error = decompress(&[0x81, 1, 0xC0, 1, 0, 0x80], 4).unwrap_err();
    assert_eq!(error.offset, 2);
    assert!(error.to_string().contains("offset 2"), "{error}");
}
