use palette::PaletteErrorKind;

fn lines(count: usize) -> String {
    "#102030\n".repeat(count)
}

fn with_line(number: usize, text: &str) -> String {
    let mut all: Vec<String> = vec!["#102030".to_string(); 256];
    all[number - 1] = text.to_string();
    all.join("\n") + "\n"
}

#[test]
fn parses_256() {
    assert_eq!(
        palette::parse(lines(256).as_bytes()).unwrap()[255],
        [0x10, 0x20, 0x30]
    );
}

#[test]
fn short_form_expands() {
    let parsed = palette::parse(with_line(1, "#abc").as_bytes()).unwrap();
    assert_eq!(parsed[0], [0xaa, 0xbb, 0xcc]);
}

#[test]
fn case_insensitive() {
    let parsed = palette::parse(with_line(1, "#AbCdEf").as_bytes()).unwrap();
    assert_eq!(parsed[0], [0xab, 0xcd, 0xef]);
}

#[test]
fn crlf_is_accepted() {
    let text = "#102030\r\n".repeat(256);
    assert!(palette::parse(text.as_bytes()).is_ok());
}

#[test]
fn final_newline_is_optional() {
    let text = lines(256);
    assert!(palette::parse(text.trim_end().as_bytes()).is_ok());
}

#[test]
fn count_255_and_257() {
    for count in [255, 257] {
        let error = palette::parse(lines(count).as_bytes()).unwrap_err();
        assert!(matches!(error.kind, PaletteErrorKind::WrongCount { found } if found == count));
    }
}

#[test]
fn empty_file_has_zero_colours() {
    let error = palette::parse(b"").unwrap_err();
    assert!(matches!(
        error.kind,
        PaletteErrorKind::WrongCount { found: 0 }
    ));
}

#[test]
fn bad_line_number() {
    let error = palette::parse(with_line(7, "red").as_bytes()).unwrap_err();
    assert_eq!(error.line, 7);
    assert!(matches!(error.kind, PaletteErrorKind::BadColor(ref text) if text == "red"));
}

#[test]
fn four_digits_rejected() {
    let error = palette::parse(with_line(1, "#abcd").as_bytes()).unwrap_err();
    assert!(matches!(error.kind, PaletteErrorKind::BadColor(_)));
}

#[test]
fn non_ascii_digits_rejected() {
    let error = palette::parse(with_line(1, "#\u{e9}\u{e9}\u{e9}").as_bytes()).unwrap_err();
    assert!(matches!(error.kind, PaletteErrorKind::BadColor(_)));
}

#[test]
fn empty_line_rejected() {
    let error = palette::parse(with_line(3, "").as_bytes()).unwrap_err();
    assert_eq!(error.line, 3);
}

#[test]
fn bad_line_wins_over_count() {
    let error = palette::parse(b"nope\n").unwrap_err();
    assert_eq!(error.line, 1);
    assert!(matches!(error.kind, PaletteErrorKind::BadColor(_)));
}

#[test]
fn binary_pal_rejected() {
    assert!(palette::parse(&[0u8; 768]).is_err());
}

#[test]
fn non_utf8_rejected() {
    let error = palette::parse(&[0xff, 0xfe]).unwrap_err();
    assert!(matches!(error.kind, PaletteErrorKind::NotUtf8));
}

#[test]
fn message_names_line() {
    let error = palette::parse(with_line(7, "red").as_bytes()).unwrap_err();
    assert!(error.to_string().contains('7'));
}
