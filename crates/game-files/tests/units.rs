use game_files::test_util::{Folder, temperate, write_yuri};
use game_files::{Building, Game, Layer, Look, PaletteKind, Types, theater_kind};
use ini::Ini;

fn types(name: &str, rules: &str, art: &str, map: &str) -> Types {
    let folder = Folder::new(&format!("units-{name}"));
    write_yuri(folder.path(), temperate("", rules, art));
    let game = Game::open(folder.path()).unwrap();
    let files = game.files(theater_kind("TEMPERATE").unwrap()).unwrap();
    Types::load(&files, &Ini::parse(map.as_bytes())).unwrap()
}

fn building(name: &str, rules: &str, art: &str) -> Building {
    types(name, rules, art, "")
        .building(theater_kind("TEMPERATE").unwrap(), "X")
        .unwrap()
}

#[test]
fn a_type_outside_the_rules_is_none() {
    let types = types("unknown", "[HTNK]\nName=Tank\n", "", "");
    let theater = theater_kind("TEMPERATE").unwrap();
    assert!(types.building(theater, "CAARMR").is_none());
    assert!(types.vehicle("CAARMR").is_none());
    assert!(types.soldier("CAARMR").is_none());
    assert!(types.vehicle("htnk").is_some());
}

#[test]
fn building_pictures_take_the_letter_of_the_theater() {
    let files = |rules: &str, art: &str| building("letter", rules, art).body.names().to_vec();
    let plain = files("[X]\nImage=INPOWR\n", "");
    assert_eq!(plain, ["inpowr.shp"]);
    let new = files("[X]\nImage=INPOWR\n", "[INPOWR]\nNewTheater=yes\n");
    assert_eq!(new, ["itpowr.shp", "igpowr.shp", "inpowr.shp"]);
    // The game treats these names so whatever their art says.
    let known = files("[X]\nImage=CAOILD\n", "");
    assert_eq!(known, ["ctoild.shp", "cgoild.shp", "caoild.shp"]);
    let yuri = files("[X]\nImage=YAYARD\n", "");
    assert_eq!(yuri, ["ytyard.shp", "ygyard.shp", "yayard.shp"]);
    let own = files("[X]\nImage=CAROCK\n", "[CAROCK]\nTheater=yes\n");
    assert_eq!(own, ["carock.tem"]);
    let other = files("[X]\n", "[X]\nImage=ROCK\n");
    assert_eq!(other, ["rock.shp"]);
}

#[test]
fn a_building_is_read_from_its_art() {
    let plain = building("plain", "[X]\n", "");
    assert_eq!(plain.foundation, [1, 1]);
    assert_eq!((plain.palette, plain.remapable), (PaletteKind::Units, true));
    assert!(plain.bib.is_none() && plain.layers.is_empty() && plain.turret.is_none());
    assert!(!plain.invisible && !plain.wall);

    let full = building(
        "full",
        "[X]\nInvisibleInGame=yes\nWall=yes\n",
        "[X]\nFoundation=4X3\nTerrainPalette=yes\nBibShape=XBB\n",
    );
    assert_eq!(full.foundation, [4, 3]);
    assert_eq!((full.palette, full.remapable), (PaletteKind::Tiles, false));
    assert_eq!(full.bib.unwrap().names(), ["xbb.shp"]);
    assert!(full.invisible && full.wall);
}

#[test]
fn layers_show_where_their_loop_starts() {
    let art = "[X]\nActiveAnim=X_A\nActiveAnimX=3\nActiveAnimY=-4\nActiveAnimYSort=362\n\
               ActiveAnimZAdjust=400\nActiveAnimDamaged=X_AD\nIdleAnim=X_C\nIdleAnimZAdjust=-5\n\
               SuperAnim=X_S\n\
               [X_A]\nLoopStart=2\nLoopEnd=9\nShadow=yes\n\
               [X_AD]\nImage=X_A\nStart=11\n\
               [X_C]\nNewTheater=yes\n";
    let layers = building("layers", "[X]\n", art).layers;
    let names = |layer: &Layer| layer.whole.picture.names().join(" ");
    assert_eq!(layers.len(), 3);
    let [active, idle, super_anim] = &layers[..] else {
        unreachable!()
    };
    assert_eq!((names(active).as_str(), active.whole.frame), ("x_a.shp", 2));
    assert!(active.whole.shadow);
    assert_eq!((active.offset, active.above), ([3, -4], false));
    let damaged = active.damaged.as_ref().unwrap();
    assert_eq!(
        (damaged.picture.names(), damaged.frame, damaged.shadow),
        (&["x_a.shp".to_string()][..], 11, false)
    );
    assert_eq!(names(idle), "xtc.shp xgc.shp x_c.shp");
    assert!(idle.above && idle.damaged.is_none());
    assert_eq!(
        (names(super_anim).as_str(), super_anim.whole.frame),
        ("x_s.shp", 0)
    );
}

#[test]
fn a_refinery_shows_its_empty_lamp_alone() {
    let art = "[X]\nActiveAnim=XL1\nActiveAnimTwo=XL2\nActiveAnimThree=XL3\nIdleAnim=X_A\n";
    let count = |rules| building("lamps", rules, art).layers.len();
    assert_eq!(count("[X]\n"), 4);
    assert_eq!(count("[X]\nRefinery=yes\n"), 2);
}

#[test]
fn a_voxel_turret_has_an_offset_and_a_barrel() {
    let rules = "[X]\nTurret=yes\nTurretAnim=OUTP\nTurretAnimIsVoxel=true\nTurretAnimX=-30\n\
                 TurretAnimY=14\n";
    let turret = building("turret", rules, "").turret.unwrap();
    assert_eq!(
        (turret.model.as_str(), turret.barrel.as_str()),
        ("outp", "outpbarl")
    );
    assert_eq!(turret.offset, [-30, 14]);
    let unnamed = "[X]\nImage=NASAM\nTurret=yes\nTurretAnimIsVoxel=yes\n";
    assert_eq!(
        building("unnamed", unnamed, "").turret.unwrap().model,
        "nasamtur"
    );
    let picture = "[X]\nTurret=yes\nTurretAnim=OUTP\n";
    assert!(building("picture", picture, "").turret.is_none());
}

#[test]
fn a_vehicle_is_a_model_or_a_picture() {
    let types = types(
        "vehicles",
        "[HTNK]\nTurret=yes\n[CAR]\nImage=AUTO\nIsTilter=no\n[SQD]\n",
        "[HTNK]\nVoxel=yes\nTurretOffset=-20\n[AUTO]\nVoxel=yes\n[SQD]\nVoxel=no\nWalkFrames=20\n",
        "",
    );
    let Look::Model(tank) = types.vehicle("HTNK").unwrap() else {
        panic!("the tank is a model");
    };
    assert_eq!((tank.body.as_str(), tank.tilts), ("htnk", true));
    let turret = tank.turret.unwrap();
    assert_eq!(
        (turret.model.as_str(), turret.barrel.as_str(), turret.offset),
        ("htnktur", "htnkbarl", [-20, 0])
    );
    let Look::Model(car) = types.vehicle("CAR").unwrap() else {
        panic!("the car is a model");
    };
    assert_eq!((car.body.as_str(), car.tilts), ("auto", false));
    assert!(car.turret.is_none());
    let Look::Picture(squid) = types.vehicle("SQD").unwrap() else {
        panic!("the squid is a picture");
    };
    assert_eq!(squid.picture.names(), ["sqd.shp"]);
    assert_eq!(
        [0, 32, 255].map(|facing| squid.frame(facing)),
        [140, 120, 0]
    );
}

#[test]
fn a_soldier_stands_in_the_frame_of_its_facing() {
    let types = types(
        "soldiers",
        "[E1]\nImage=GI\n[CAML]\nImage=JOSH\n",
        "[GI]\nSequence=GISequence\nRemapable=yes\n[GISequence]\nReady=5,1,2\n[JOSH]\n",
        "",
    );
    let soldier = types.soldier("E1").unwrap();
    assert_eq!(soldier.picture.names(), ["gi.shp"]);
    assert!(soldier.remapable);
    // Picture facings turn the other way from map facings.
    assert_eq!(
        [0, 64, 255].map(|facing| soldier.frame(facing)),
        [19, 15, 5]
    );
    let animal = types.soldier("CAML").unwrap();
    assert!(!animal.remapable);
    assert_eq!(animal.frame(0), 0, "no sequence");
}

#[test]
fn radar_colours_come_from_the_rules() {
    let rules = "[ORE]\nRadarColor=220, 200,0\n[BRIDGE]\nRadarColor=115,115,115;92,92,92\n\
                 [HIDDEN]\nRadarColor=1,2,3\nRadarInvisible = true\n[BAD]\nRadarColor=1,2\n";
    let types = types("radar", rules, "", "");
    assert_eq!(types.radar_colour("ore"), Some([220, 200, 0]));
    assert_eq!(types.radar_colour("BRIDGE"), Some([115, 115, 115]));
    for none in ["HIDDEN", "BAD", "GONE"] {
        assert_eq!(types.radar_colour(none), None, "{none}");
    }
    assert!(types.is_on_radar("BAD") && !types.is_on_radar("HIDDEN"));
    assert!(!types.is_on_radar("GONE"));
}

#[test]
fn house_colours_are_hue_saturation_and_value() {
    let rules = "[Colors]\nGold=43,239,255\nDarkRed=0,230,255\nGrey=0,0,131\nBlue=170,255,255\n\
                 [Neutral]\nColor=Grey\n[Russians]\nColor=DarkRed\n";
    let map = "[Alex House]\nColor=gold\n[Russians]\nColor=Blue\n[Nobody]\nColor=None\n";
    let types = types("colours", rules, "", map);
    assert_eq!(types.house_colour("Neutral"), Some([131, 131, 131]));
    assert_eq!(types.house_colour("alex house"), Some([252, 255, 16]));
    assert_eq!(types.house_colour("Russians"), Some([0, 0, 255]));
    assert_eq!(types.house_colour("Nobody"), None);
    assert_eq!(types.house_colour("Gone"), None);
}
