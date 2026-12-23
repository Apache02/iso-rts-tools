use mapfile::lzo::{self, LzoErrorKind};

const LITERAL_ONLY: [u8; 9] = [17 + 5, b'h', b'e', b'l', b'l', b'o', 0x11, 0, 0];
// "abc" as a literal, then an M2 match of length 6 at distance 3, then the end marker.
const LITERAL_THEN_MATCH: [u8; 9] = [17 + 3, b'a', b'b', b'c', 168, 0, 0x11, 0, 0];

#[test]
fn literal_only() {
    assert_eq!(lzo::decompress(&LITERAL_ONLY, 5).unwrap(), b"hello");
}

#[test]
fn literal_then_match() {
    assert_eq!(
        lzo::decompress(&LITERAL_THEN_MATCH, 9).unwrap(),
        b"abcabcabc"
    );
}

#[test]
fn every_truncation_is_an_error() {
    for (src, len) in [(&LITERAL_ONLY[..], 5), (&LITERAL_THEN_MATCH[..], 9)] {
        for n in 0..src.len() {
            assert!(lzo::decompress(&src[..n], len).is_err(), "length {n}");
        }
    }
}

#[test]
fn distance_before_start_is_an_error() {
    let src = [17 + 1, b'a', 168, 0, 0x11, 0, 0];
    let error = lzo::decompress(&src, 7).unwrap_err();
    assert_eq!(error.kind, LzoErrorKind::BadDistance);
}

const END: [u8; 3] = [0x11, 0, 0];

/// A literal run of `data` without the end marker.
fn literal_run(data: &[u8]) -> Vec<u8> {
    let mut stream = mapfile::test_util::lzo_literal(data);
    stream.truncate(stream.len() - END.len());
    stream
}

/// Bytes that do not repeat at short distances.
fn pattern(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i % 251) as u8).collect()
}

fn decode(stream: &[u8], expected: &[u8]) {
    assert_eq!(lzo::decompress(stream, expected.len()).unwrap(), expected);
}

#[test]
fn m3_match() {
    // "abcd", then M3 length 5 at distance 4: t = 32 | (5 - 2), distance field (4 - 1) << 2.
    decode(
        &[17 + 4, b'a', b'b', b'c', b'd', 35, 12, 0, 0x11, 0, 0],
        b"abcdabcda",
    );
}

#[test]
fn m3_match_with_long_length() {
    // "ab", then M3 with length field 0: 31 + 255 + 5 = 291, copying 293 bytes at distance 2.
    let mut stream = vec![17 + 2, b'a', b'b', 32, 0, 5, 4, 0];
    stream.extend_from_slice(&END);
    let expected: Vec<u8> = (0..295)
        .map(|i| if i % 2 == 0 { b'a' } else { b'b' })
        .collect();
    decode(&stream, &expected);
}

#[test]
fn m1_match_after_trailing_literal() {
    // "xyz"; M2 length 3 at distance 3 carrying one literal "q"; then M1 of 2 bytes at distance 2.
    decode(
        &[17 + 3, b'x', b'y', b'z', 73, 0, b'q', 4, 0, 0x11, 0, 0],
        b"xyzxyzqzq",
    );
}

#[test]
fn far_match_right_after_a_literal_run() {
    // A long literal run, then an instruction below 16: 3 bytes at distance 1 + 0x800.
    let data = pattern(2100);
    let mut stream = literal_run(&data);
    stream.extend_from_slice(&[0, 0]);
    stream.extend_from_slice(&END);
    let mut expected = data.clone();
    let start = data.len() - (1 + 0x800);
    expected.extend_from_slice(&data[start..start + 3]);
    decode(&stream, &expected);
}

#[test]
fn m4_match() {
    // A literal run past 16 KiB, then M4 length 4 at distance 0x4000 + 5: t = 16 | (4 - 2).
    let data = pattern(0x4010);
    let mut stream = literal_run(&data);
    stream.extend_from_slice(&[18, 5 << 2, 0]);
    stream.extend_from_slice(&END);
    let mut expected = data.clone();
    let start = data.len() - (0x4000 + 5);
    expected.extend_from_slice(&data[start..start + 4]);
    decode(&stream, &expected);
}

#[test]
fn wrong_output_length_is_an_error() {
    assert!(lzo::decompress(&LITERAL_ONLY, 4).is_err());
    assert!(lzo::decompress(&LITERAL_ONLY, 6).is_err());
}
