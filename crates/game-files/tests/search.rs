use std::path::{Path, PathBuf};

use game_files::test_util::{Folder, write_game};
use game_files::{Game, theater_kind};

/// Bytes no archive starts with: a count with no index after it.
const GARBAGE: [u8; 6] = [0xff; 6];

fn file(name: &str, content: &str) -> (String, Vec<u8>) {
    (name.to_string(), content.as_bytes().to_vec())
}

fn read(dir: &Path, theater: &str, name: &str) -> Option<String> {
    let game = Game::open(dir).unwrap();
    let files = game.files(theater_kind(theater).unwrap()).unwrap();
    files
        .read(name)
        .map(|bytes| String::from_utf8(bytes).unwrap())
}

#[test]
fn later_patches_win() {
    let folder = Folder::new("search-patches");
    // From the last place searched to the first.
    let mut archives = vec![
        ("ra2.mix", vec![file("a.ini", "ra2")]),
        ("ra2.mix/local.mix", vec![file("a.ini", "local")]),
        ("ra2md.mix", vec![file("a.ini", "ra2md")]),
        ("ra2md.mix/localmd.mix", vec![file("a.ini", "localmd")]),
        ("expandmd01.mix", vec![file("a.ini", "01")]),
        ("expandmd06.mix", vec![file("a.ini", "06")]),
    ];
    for expected in ["06", "01", "localmd", "ra2md", "local", "ra2"] {
        write_game(folder.path(), &archives);
        assert_eq!(
            read(folder.path(), "SNOW", "A.ini").as_deref(),
            Some(expected)
        );
        // Without its file the archive stays, so that the game is still whole.
        let (_, files) = archives
            .iter_mut()
            .rfind(|(_, files)| !files.is_empty())
            .unwrap();
        files.clear();
    }
    write_game(folder.path(), &archives);
    assert_eq!(read(folder.path(), "SNOW", "a.ini"), None);
}

#[test]
fn only_the_theaters_own_archives_are_searched() {
    let folder = Folder::new("search-theater");
    write_game(
        folder.path(),
        &[
            ("ra2.mix/snow.mix", vec![file("gawall.shp", "snow")]),
            ("ra2md.mix", vec![]),
        ],
    );
    assert!(read(folder.path(), "SNOW", "gawall.shp").is_some());
    assert!(read(folder.path(), "TEMPERATE", "gawall.shp").is_none());
}

#[test]
fn theaters_match_ignoring_case() {
    assert_eq!(theater_kind(" Snow").unwrap().letter, 'A');
    assert_eq!(theater_kind("NEWURBAN").unwrap().extension, "ubn");
    assert!(theater_kind("MARS").is_none());
}

#[test]
fn a_yuri_theater_needs_yuris_revenge() {
    let folder = Folder::new("search-yuri");
    write_game(folder.path(), &[("ra2.mix", vec![])]);
    let game = Game::open(folder.path()).unwrap();
    assert!(!game.has_yuri());
    let Err(error) = game.files(theater_kind("DESERT").unwrap()) else {
        panic!("DESERT opened without Yuri's Revenge");
    };
    assert!(error.to_string().contains("Yuri's Revenge"), "{error}");
    assert!(game.files(theater_kind("SNOW").unwrap()).is_ok());
}

#[test]
fn a_broken_patch_is_a_warning() {
    let folder = Folder::new("search-broken");
    write_game(
        folder.path(),
        &[
            ("ra2.mix", vec![file("a.ini", "ra2")]),
            ("ra2md.mix", vec![]),
        ],
    );
    std::fs::write(folder.path().join("expandmd02.mix"), GARBAGE).unwrap();
    let game = Game::open(folder.path()).unwrap();
    assert_eq!(game.warnings.len(), 1);
    assert!(
        game.warnings[0].contains("expandmd02.mix"),
        "{:?}",
        game.warnings
    );
    assert_eq!(read(folder.path(), "SNOW", "a.ini").as_deref(), Some("ra2"));

    std::fs::write(folder.path().join("ra2.mix"), GARBAGE).unwrap();
    let Err(error) = Game::open(folder.path()) else {
        panic!("a broken ra2.mix opened");
    };
    assert!(error.to_string().contains("ra2.mix"), "{error}");
}

#[test]
fn a_broken_nested_archive_is_a_warning() {
    let folder = Folder::new("search-nested");
    write_game(
        folder.path(),
        &[(
            "ra2.mix",
            vec![
                ("local.mix".to_string(), GARBAGE.to_vec()),
                file("a.ini", "ra2"),
            ],
        )],
    );
    let game = Game::open(folder.path()).unwrap();
    let files = game.files(theater_kind("SNOW").unwrap()).unwrap();
    assert_eq!(files.warnings.len(), 1);
    assert!(files.warnings[0].contains("ra2.mix/local.mix"));
    assert_eq!(files.read("a.ini").unwrap(), b"ra2");
}

/// The message about a file that is missing from these archives.
fn missing(dir: &Path, name: &str) -> String {
    let game = Game::open(dir).unwrap();
    let files = game.files(theater_kind("SNOW").unwrap()).unwrap();
    files.missing(name).to_string()
}

#[test]
fn a_missing_file_is_told_with_the_damaged_archives() {
    let folder = Folder::new("search-missing");
    let nested = ("local.mix".to_string(), GARBAGE.to_vec());
    write_game(folder.path(), &[("ra2.mix", vec![nested])]);
    std::fs::write(folder.path().join("expandmd02.mix"), GARBAGE).unwrap();
    let message = missing(folder.path(), "rules.ini");
    for part in ["have no rules.ini", "expandmd02.mix", "ra2.mix/local.mix"] {
        assert!(message.contains(part), "{message}");
    }
}

#[test]
fn a_file_cut_off_with_its_archive_is_not_called_absent() {
    let folder = Folder::new("search-cut");
    write_game(
        folder.path(),
        &[("ra2.mix", vec![file("a.ini", "content")])],
    );
    let path = folder.path().join("ra2.mix");
    let bytes = std::fs::read(&path).unwrap();
    std::fs::write(&path, &bytes[..bytes.len() - 3]).unwrap();
    let message = missing(folder.path(), "a.ini");
    assert!(message.starts_with("ra2.mix/a.ini: "), "{message}");
    assert!(!message.contains("have no"), "{message}");
}

#[test]
fn archive_names_ignore_case() {
    let folder = Folder::new("search-case");
    write_game(folder.path(), &[("ra2.mix", vec![file("a.ini", "x")])]);
    let from: PathBuf = folder.path().join("ra2.mix");
    std::fs::rename(from, folder.path().join("RA2.MIX")).unwrap();
    assert!(read(folder.path(), "SNOW", "a.ini").is_some());
}
