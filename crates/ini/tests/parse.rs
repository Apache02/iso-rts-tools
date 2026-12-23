use ini::Ini;

fn entries(ini: &Ini, section: &str) -> Vec<(String, String)> {
    ini.section(section)
        .unwrap()
        .entries()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[test]
fn reads_sections_and_keys() {
    let ini = Ini::parse(b"[A]\nx = 1\n[B]\ny=2");
    assert_eq!(ini.section("A").unwrap().get("x"), Some("1"));
    assert_eq!(ini.section("B").unwrap().get("y"), Some("2"));
    let names: Vec<&str> = ini.sections().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["A", "B"]);
    assert!(ini.section("C").is_none());
}

#[test]
fn strips_comments_and_spaces() {
    let ini = Ini::parse(b"[S] ; c\n k = v ; note\n;whole line\n");
    let section = ini.section("S").unwrap();
    assert_eq!(section.get("k"), Some("v"));
    assert_eq!(section.entries().count(), 1);
}

#[test]
fn repeated_section_and_key() {
    let ini = Ini::parse(b"[S]\na=1\nb=2\n[T]\n[S]\na=3");
    assert_eq!(
        entries(&ini, "S"),
        [("a".into(), "3".into()), ("b".into(), "2".into())]
    );
    assert_eq!(ini.sections().count(), 2);
}

#[test]
fn an_overlay_replaces_and_adds_keys() {
    let mut rules = Ini::parse(b"[OverlayTypes]\n1=GASAND\n2=CYCL\n[GASAND]\nWall=yes\nImage=A\n");
    rules.overlay(&Ini::parse(
        b"[GASAND]\nImage=B\n[OverlayTypes]\n3=NEW\n[NEW]\nWall=no\n",
    ));
    assert_eq!(rules.section("GASAND").unwrap().get("Wall"), Some("yes"));
    assert_eq!(rules.section("GASAND").unwrap().get("Image"), Some("B"));
    let types: Vec<_> = rules
        .section("OverlayTypes")
        .unwrap()
        .entries()
        .map(|(_, v)| v)
        .collect();
    assert_eq!(types, ["GASAND", "CYCL", "NEW"]);
    assert_eq!(rules.section("NEW").unwrap().get("Wall"), Some("no"));
}

#[test]
fn skips_junk_lines() {
    let ini = Ini::parse(b"garbage\n[S]\nnovalue\nk=v\n[broken\n");
    assert_eq!(entries(&ini, "S"), [("k".into(), "v".into())]);
}

#[test]
fn latin1_bytes_survive() {
    let ini = Ini::parse(b"[S]\r\nk=\xe9\r\n");
    assert_eq!(ini.section("S").unwrap().get("k"), Some("é"));
}
