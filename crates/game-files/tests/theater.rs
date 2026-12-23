use game_files::test_util::{
    Folder, TestFile, temperate, text_file, tiles_ini, write_game, write_yuri,
};
use game_files::{Files, Game, PaletteKind, Theater, theater_kind};
use tmp::test_util::{TestTile, build_tmp, build_tmp_sized};

fn tile(name: &str, fill: u8) -> TestFile {
    (
        name.to_string(),
        build_tmp([1, 1], &[Some(TestTile::plain(fill))]),
    )
}

fn files(folder: &Folder) -> Files {
    Game::open(folder.path())
        .unwrap()
        .files(theater_kind("TEMPERATE").unwrap())
        .unwrap()
}

/// A TEMPERATE theater with these sets and files.
fn theater(name: &str, ini: &str, tiles: Vec<TestFile>) -> Theater {
    let folder = Folder::new(&format!("theater-{name}"));
    let mut all = temperate(ini, "", "");
    all.extend(tiles);
    write_yuri(folder.path(), all);
    Theater::load(&files(&folder)).unwrap()
}

#[test]
fn tiles_come_in_order_of_their_sets() {
    let theater = theater(
        "order",
        &tiles_ini(&[("Clear", "2"), ("Cliff", "1")]),
        vec![
            tile("clear01.tem", 3),
            tile("clear02.tem", 4),
            tile("cliff01.tem", 5),
        ],
    );
    assert_eq!(theater.tile_count(), 3);
    assert_eq!(theater.tile_file(2, 0, 0), Some("cliff01.tem"));
    let block = theater.variants(1)[0].blocks[0].as_ref().unwrap();
    assert_eq!(block.diamond[28], 4);
    assert!(theater.broken.is_empty());
}

#[test]
fn palettes_are_told_apart() {
    let theater = theater("palettes", "", vec![]);
    // 6-bit 10, 20 and 30 widened to 8 bits.
    for (kind, grey) in [
        (PaletteKind::Tiles, 40),
        (PaletteKind::Objects, 81),
        (PaletteKind::Units, 121),
    ] {
        assert_eq!(theater.palettes[kind as usize][7], [grey; 3], "{kind:?}");
    }
}

#[test]
fn variants_are_found_without_the_plain_file() {
    let theater = theater(
        "variants",
        &tiles_ini(&[("Clear", "1")]),
        vec![tile("clear01a.tem", 3), tile("clear01g.tem", 4)],
    );
    assert_eq!(theater.variants(0).len(), 2);
}

#[test]
fn the_variant_is_chosen_by_position() {
    let tiles = || vec![tile("clear01.tem", 3), tile("clear01a.tem", 4)];
    let ini = tiles_ini(&[("Clear", "1")]);
    let first = theater("stable-1", &ini, tiles());
    let second = theater("stable-2", &ini, tiles());
    let names = ["clear01.tem", "clear01a.tem"];
    let mut seen = [false; 2];
    let mut same_neighbours = 0;
    for x in 0..16 {
        for y in 0..16 {
            let variant = first.variant_for(0, x, y).unwrap();
            assert_eq!(second.variant_for(0, x, y), Some(variant));
            assert_eq!(first.tile_file(0, x, y), Some(names[variant]));
            seen[variant] = true;
            same_neighbours += usize::from(first.variant_for(0, x + 1, y) == Some(variant));
        }
    }
    assert_eq!(seen, [true, true]);
    // In a checkerboard no two horizontal neighbours would share a variant.
    assert!(same_neighbours > 0);
}

#[test]
fn bridge_tiles_always_use_the_first_variant() {
    // Their other variants are damaged pictures.
    let sets = tiles_ini(&[("Clear", "1"), ("Ovrps", "1")]);
    let theater = theater(
        "bridge",
        &format!("[General]\nBridgeSet=1\n{sets}"),
        vec![
            tile("clear01.tem", 3),
            tile("clear01a.tem", 4),
            tile("ovrps01.tem", 5),
            tile("ovrps01a.tem", 6),
        ],
    );
    assert!((0..16).all(|x| theater.variant_for(1, x, 0) == Some(0)));
    assert!((0..16).any(|x| theater.variant_for(0, x, 0) == Some(1)));
}

#[test]
fn a_tile_without_a_file_keeps_the_numbering() {
    let theater = theater(
        "numbering",
        &tiles_ini(&[("", "1"), ("Gone", "1"), ("Clear", "1")]),
        vec![tile("clear01.tem", 3)],
    );
    assert_eq!(theater.variant_for(0, 0, 0), None);
    assert_eq!(theater.tile_file(1, 0, 0), None);
    assert_eq!(theater.tile_file(2, 0, 0), Some("clear01.tem"));
    assert_eq!(theater.variant_for(3, 0, 0), None);
}

#[test]
fn a_huge_set_stops_at_the_last_tile_number() {
    let theater = theater(
        "huge",
        &tiles_ini(&[("", "4000000000"), ("Next", "1")]),
        vec![],
    );
    assert_eq!(theater.tile_count(), usize::from(u16::MAX) + 1);
}

#[test]
fn a_broken_tile_is_listed_and_the_rest_load() {
    let other_size = build_tmp_sized([1, 1], [48, 48], &[Some(TestTile::plain(3))]);
    let theater = theater(
        "broken",
        &tiles_ini(&[("Clear", "2"), ("Tree", "1")]),
        vec![
            ("clear01.tem".to_string(), vec![1; 10]),
            tile("clear02.tem", 3),
            ("tree01.tem".to_string(), other_size),
        ],
    );
    assert_eq!(theater.broken.len(), 1, "{:?}", theater.broken);
    assert!(theater.broken[0].starts_with("clear01.tem: "));
    assert_eq!(theater.tile_file(1, 0, 0), Some("clear02.tem"));
    assert_eq!(theater.variant_for(2, 0, 0), None);
}

#[test]
fn a_missing_file_is_named() {
    for gone in ["unittem.pal", "temperatmd.ini"] {
        let folder = Folder::new(&format!("theater-without-{gone}"));
        let mut all = temperate("", "", "");
        all.retain(|(name, _)| name != gone);
        write_yuri(folder.path(), all);
        let Err(error) = Theater::load(&files(&folder)) else {
            panic!("the theater loaded without {gone}");
        };
        assert!(error.to_string().contains(gone), "{error}");
    }
}

#[test]
fn without_yuris_revenge_the_first_games_catalogue_is_read() {
    let folder = Folder::new("theater-ra2");
    let mut all = temperate("", "", "");
    all.push(text_file(
        "temperat.ini",
        &tiles_ini(&[("Clear", "1"), ("Cliff", "2")]),
    ));
    write_game(folder.path(), &[("ra2.mix", all)]);
    assert_eq!(Theater::load(&files(&folder)).unwrap().tile_count(), 3);
}
