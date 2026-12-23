use std::path::PathBuf;

use mix::Archive;
use mix::test_util::{Form, build_mix};

const FORMS: [Form; 4] = [Form::Old, Form::Plain, Form::Checksum, Form::Encrypted];
const ENTRIES: [(&str, &[u8]); 2] = [("a.pal", b"one"), ("rules.ini", b"three")];

#[test]
fn ids_match_the_games() {
    // One name of each length modulo four; the values are entries of the real archives.
    assert_eq!(mix::id("snow.mix"), 0xa226_651e);
    assert_eq!(mix::id("local.mix"), 0xa854_8fd9);
    assert_eq!(mix::id("gawall.shp"), 0x7d68_38fa);
    assert_eq!(mix::id("clear01.tem"), 0xb157_504f);
    assert_eq!(mix::id("LOCAL.MIX"), mix::id("local.mix"));
}

#[test]
fn every_form_gives_its_entries() {
    for form in FORMS {
        let archive = Archive::from_bytes(build_mix(form, &ENTRIES)).unwrap();
        assert_eq!(archive.len(), 2);
        assert_eq!(archive.read("A.PAL").unwrap().unwrap(), b"one");
        assert_eq!(archive.read("rules.ini").unwrap().unwrap(), b"three");
        assert!(archive.read("art.ini").is_none());
    }
}

#[test]
fn entries_are_read_by_their_ids() {
    let archive = Archive::from_bytes(build_mix(Form::Encrypted, &ENTRIES)).unwrap();
    let ids = archive.ids();
    assert!(ids.is_sorted());
    let mut contents: Vec<Vec<u8>> = ids
        .into_iter()
        .map(|id| archive.read_id(id).unwrap().unwrap())
        .collect();
    contents.sort();
    assert_eq!(contents, [b"one".to_vec(), b"three".to_vec()]);
    assert!(archive.read_id(1).is_none());
}

struct TempFile(PathBuf);

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[test]
fn a_nested_archive_reads_through_its_parent() {
    let inner = build_mix(Form::Encrypted, &ENTRIES);
    let outer = build_mix(Form::Plain, &[("first.txt", b"x"), ("local.mix", &inner)]);
    let file = TempFile(std::env::temp_dir().join(format!("mix-nested-{}", std::process::id())));
    std::fs::write(&file.0, outer).unwrap();

    let archive = Archive::open(&file.0).unwrap();
    let nested = archive.nested("local.mix").unwrap().unwrap();
    assert_eq!(nested.read("a.pal").unwrap().unwrap(), b"one");
    assert_eq!(nested.read("rules.ini").unwrap().unwrap(), b"three");
    assert!(archive.nested("cache.mix").is_none());
    assert!(archive.nested("first.txt").unwrap().is_err());
}

#[test]
fn a_nested_archive_does_not_reach_past_its_end() {
    let mut inner = build_mix(Form::Plain, &ENTRIES);
    inner.pop();
    let outer = build_mix(Form::Plain, &[("local.mix", &inner), ("next", b"secret")]);
    let nested = Archive::from_bytes(outer).unwrap();
    let nested = nested.nested("local.mix").unwrap().unwrap();
    assert!(nested.read("rules.ini").unwrap().is_err());
}

#[test]
fn every_truncation_is_an_error_or_a_smaller_archive() {
    for form in FORMS {
        let bytes = build_mix(form, &ENTRIES);
        for length in 0..bytes.len() {
            if let Ok(archive) = Archive::from_bytes(bytes[..length].to_vec()) {
                let whole = ENTRIES
                    .iter()
                    .filter(|(name, _)| matches!(archive.read(name), Some(Ok(_))))
                    .count();
                assert!(whole < ENTRIES.len(), "{form:?} cut to {length}");
            }
        }
    }
}

#[test]
fn an_entry_past_the_end_fails_alone() {
    for form in FORMS {
        let mut bytes = build_mix(form, &ENTRIES);
        bytes.pop();
        let archive = Archive::from_bytes(bytes).unwrap();
        assert_eq!(archive.read("a.pal").unwrap().unwrap(), b"one");
        assert!(archive.read("rules.ini").unwrap().is_err());
    }
}

#[test]
fn a_count_larger_than_the_file_is_an_error() {
    assert!(Archive::from_bytes(vec![0xff, 0xff, 0, 0, 0, 0]).is_err());
}
