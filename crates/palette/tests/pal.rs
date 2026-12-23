use palette::{PAL_SIZE, PaletteErrorKind};

/// A binary palette where colour `i` is `[i, i / 2, value]`, cut to `max`.
fn pal(max: u8, value: u8) -> Vec<u8> {
    let cut = |v: usize| (v % (usize::from(max) + 1)) as u8;
    (0..256usize)
        .flat_map(|i| [cut(i), cut(i / 2), value])
        .collect()
}

#[test]
fn six_bit_values_are_widened() {
    let parsed = palette::parse_pal(&pal(63, 63)).unwrap();
    assert_eq!(parsed[0], [0, 0, 255]);
    assert_eq!(parsed[1][0], 4);
    assert_eq!(parsed[32][0], 130);
    assert_eq!(parsed[63][0], 255);
}

#[test]
fn eight_bit_values_are_kept() {
    let parsed = palette::parse_pal(&pal(255, 64)).unwrap();
    assert_eq!(parsed[200], [200, 100, 64]);
    assert_eq!(parsed[3], [3, 1, 64]);
}

#[test]
fn wrong_size_is_error() {
    for len in [0, PAL_SIZE - 1, PAL_SIZE + 1] {
        let error = palette::parse_pal(&vec![0; len]).unwrap_err();
        assert_eq!(error.kind, PaletteErrorKind::WrongSize { found: len });
        assert!(error.to_string().contains("768"));
    }
}

#[test]
fn parse_any_picks_by_size() {
    let binary = palette::parse_any(&pal(255, 7)).unwrap();
    assert_eq!(binary[10], [10, 5, 7]);
    let text = "#102030\n".repeat(256);
    assert_eq!(
        palette::parse_any(text.as_bytes()).unwrap()[0],
        [0x10, 0x20, 0x30]
    );
}

#[test]
fn shortest_text_palette_is_longer_than_binary() {
    let text = vec!["#abc"; 256].join("\n");
    assert!(text.len() > PAL_SIZE);
    assert!(palette::parse_any(text.as_bytes()).is_ok());
}
