use game_files::test_util::{Folder, TestFile, temperate, text_file, write_game, write_yuri};
use game_files::{Files, Game, PaletteKind, Types, theater_kind};
use ini::Ini;
use shp::test_util::{TestFrame, build_shp};

/// A picture told apart by its width.
fn picture(name: &str, width: u16) -> TestFile {
    let frame = TestFrame {
        rect: [0; 4],
        flags: 0,
        data: None,
    };
    (name.to_string(), build_shp([width, 1], &[frame]))
}

fn open(folder: &Folder) -> Files {
    Game::open(folder.path())
        .unwrap()
        .files(theater_kind("TEMPERATE").unwrap())
        .unwrap()
}

/// The files and types of an installation with these rules, art, map and pictures.
fn load(
    name: &str,
    rules: &str,
    art: &str,
    map: &str,
    pictures: Vec<TestFile>,
) -> (Folder, Files, Types) {
    let folder = Folder::new(&format!("types-{name}"));
    let mut all = temperate("", rules, art);
    all.extend(pictures);
    write_yuri(folder.path(), all);
    let files = open(&folder);
    let types = Types::load(&files, &Ini::parse(map.as_bytes())).unwrap();
    (folder, files, types)
}

fn overlay_width(files: &Files, types: &Types, name: &str) -> Option<u16> {
    types
        .overlay_picture(files, name)
        .unwrap()
        .map(|shp| shp.width)
}

#[test]
fn new_theater_pictures_fall_back_to_the_generic_one_and_the_plain_one() {
    let mut pictures = vec![
        picture("gawall.shp", 3),
        picture("ggwall.shp", 2),
        picture("gtwall.shp", 1),
    ];
    for expected in [1, 2, 3] {
        let (_folder, files, types) = load(
            &format!("new-theater-{expected}"),
            "",
            "[GAWALL]\nNewTheater=yes\n",
            "",
            pictures.clone(),
        );
        assert_eq!(overlay_width(&files, &types, "GAWALL"), Some(expected));
        pictures.pop();
    }
}

#[test]
fn a_type_without_a_theater_uses_the_plain_picture() {
    let pictures = vec![picture("crate.shp", 1), picture("ctate.shp", 2)];
    let (_folder, files, types) = load("plain", "", "", "", pictures);
    assert_eq!(overlay_width(&files, &types, "CRATE"), Some(1));
    assert_eq!(overlay_width(&files, &types, "GONE"), None);
}

#[test]
fn an_image_key_names_the_picture() {
    let (_folder, files, types) = load(
        "image",
        "[BRIDGE1]\nImage=BRIDGE\n",
        "[BRIDGE]\nTheater=yes\n",
        "",
        vec![picture("bridge.tem", 5), picture("bridge.shp", 6)],
    );
    assert_eq!(overlay_width(&files, &types, "BRIDGE1"), Some(5));
}

#[test]
fn art_sections_match_ignoring_case() {
    let (_folder, files, types) = load(
        "case",
        "[Bridge1]\nImage=Bridge\n",
        "[BRIDGE]\nTheater=True\n",
        "",
        vec![picture("bridge.tem", 5)],
    );
    assert_eq!(overlay_width(&files, &types, "BRIDGE1"), Some(5));
}

#[test]
fn terrain_objects_are_theater_files() {
    let (_folder, files, types) = load(
        "objects",
        "",
        "",
        "[TROCK01]\nImage=TROCK02\n",
        vec![picture("tree05.tem", 1), picture("trock02.tem", 2)],
    );
    let width = |name| {
        types
            .object_picture(&files, name)
            .unwrap()
            .map(|shp| shp.width)
    };
    assert_eq!(width("TREE05"), Some(1));
    // The map's own rules lie over the game's.
    assert_eq!(width("TROCK01"), Some(2));
    assert_eq!(width("TREE99"), None);
}

#[test]
fn a_broken_picture_is_an_error_naming_the_file() {
    let broken = vec![("tree06.tem".to_string(), vec![1, 2, 3])];
    let (_folder, files, types) = load("broken", "", "", "", broken);
    let error = types.object_picture(&files, "TREE06").unwrap_err();
    assert!(error.starts_with("tree06.tem: "), "{error}");
}

#[test]
fn placing_follows_the_rules() {
    let rules = "[TIB01]\nTiberium=yes\n[TIB2_13]\nTiberium=yes\n[TIB2_14]\nTiberium=yes\n\
                 [GAWALL]\nWall=yes\n[TRACKS01]\nLand=Railroad\n[RAILBRDG1]\nLand=Railroad\n";
    let (_folder, _, types) = load("placing", rules, "", "", vec![]);
    let p = |name| types.overlay_placing(name);
    assert_eq!(
        (p("TIB01").palette, p("TIB01").y_offset),
        (PaletteKind::Objects, -12)
    );
    assert_eq!(
        (p("GAWALL").palette, p("GAWALL").y_offset),
        (PaletteKind::Units, -12)
    );
    assert_eq!(p("CRATE").y_offset, -12);
    assert_eq!(p("TRACKS01").y_offset, -1);
    for name in ["BRIDGE1", "RAILBRDG1"] {
        let placing = p(name);
        assert_eq!(
            (placing.y_offset, placing.height, placing.shadow),
            (-16, 4, false),
            "{name}"
        );
    }
    assert_eq!(
        (p("BRIDGEB2").y_offset, p("BRIDGEB2").frame_shift),
        (-31, 1)
    );
    assert_eq!((p("LOBRDG05").height, p("LOBRDG05").shadow), (1, true));
    assert_eq!((p("TIB2_14").frame_shift, p("TIB2_13").frame_shift), (1, 0));
    let other = p("SROCK01");
    assert_eq!(
        (other.palette, other.y_offset, other.height, other.shadow),
        (PaletteKind::Tiles, 0, 0, true)
    );
}

#[test]
fn an_ore_tree_uses_the_units_palette() {
    let (_folder, _, types) = load(
        "ore-tree",
        "[TIBTRE01]\nSpawnsTiberium=yes\n",
        "",
        "",
        vec![],
    );
    let ore = types.object_placing("TIBTRE01");
    assert_eq!((ore.palette, ore.y_offset), (PaletteKind::Units, -9));
    let tree = types.object_placing("TREE05");
    assert_eq!((tree.palette, tree.y_offset), (PaletteKind::Tiles, 0));
}

#[test]
fn overlay_numbers_are_positions_in_the_list() {
    let (_folder, _, types) = load(
        "numbers",
        "[OverlayTypes]\n1=GASAND\n3=CYCL\n",
        "",
        "[OverlayTypes]\n200=NEW\n",
        vec![],
    );
    let names = [0, 1, 2, 3].map(|number| types.overlay_name(number));
    assert_eq!(names, [Some("GASAND"), Some("CYCL"), Some("NEW"), None]);
}

#[test]
fn without_yuris_revenge_the_first_games_rules_are_read() {
    let folder = Folder::new("types-ra2");
    let mut all = temperate("", "[OverlayTypes]\n1=YURI\n", "");
    all.push(text_file("rules.ini", "[OverlayTypes]\n1=GASAND\n"));
    write_game(folder.path(), &[("ra2.mix", all)]);
    let Err(error) = Types::load(&open(&folder), &Ini::default()) else {
        panic!("the types loaded without art.ini");
    };
    assert!(error.to_string().contains("art.ini"), "{error}");

    write_game(
        folder.path(),
        &[(
            "ra2.mix",
            vec![
                text_file("rules.ini", "[OverlayTypes]\n1=GASAND\n"),
                text_file("art.ini", ""),
            ],
        )],
    );
    let types = Types::load(&open(&folder), &Ini::default()).unwrap();
    assert_eq!(types.overlay_name(0), Some("GASAND"));
}
