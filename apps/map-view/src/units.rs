//! What a map places in `[Structures]`, `[Units]`, `[Aircraft]` and `[Infantry]`, as sprites.

use std::collections::BTreeMap;

use game_files::{Files, Theater, Types};
use gfx::sprites::{Sprite, SpriteFrame};
use mapfile::MapFile;

use crate::artist::Artist;
use crate::{buildings, infantry, vehicles};

const NOT_IN_RULES: &str = "not in the rules";

type Standing = BTreeMap<(i16, i16), Vec<usize>>;

/// The sprites of a map's buildings, vehicles and infantry.
pub struct UnitSprites {
    pub buildings: Vec<Sprite>,
    /// Aircraft too.
    pub vehicles: Vec<Sprite>,
    pub infantry: Vec<Sprite>,
    /// The buildings on each cell, by their number in the map's `structures`.
    standing: Standing,
    /// One line per thing that is not drawn as it should be, sorted, each once.
    pub problems: Vec<String>,
}

impl UnitSprites {
    /// The frames are added to `frames`.
    pub fn new(
        map: &MapFile,
        files: &Files,
        theater: &Theater,
        types: &Types,
        frames: &mut Vec<SpriteFrame>,
    ) -> UnitSprites {
        let mut artist = Artist::new(map, files, theater, types, frames);
        let (buildings, standing) = draw_buildings(&mut artist);
        UnitSprites {
            buildings,
            standing,
            vehicles: draw_vehicles(&mut artist),
            infantry: draw_infantry(&mut artist),
            problems: artist.problems.into_iter().collect(),
        }
    }

    /// The buildings whose foundation covers a cell, by their number in the map's `structures`.
    pub fn buildings_on(&self, x: i16, y: i16) -> &[usize] {
        self.standing.get(&(x, y)).map_or(&[], Vec::as_slice)
    }
}

fn draw_buildings(artist: &mut Artist) -> (Vec<Sprite>, Standing) {
    let (map, types, theater) = (artist.map, artist.types, artist.theater.kind);
    let types: Vec<_> = map
        .structures
        .iter()
        .map(|structure| types.building(theater, &structure.id))
        .collect();
    let all = || map.structures.iter().zip(&types);
    let walls = all()
        .filter(|(_, building)| building.as_ref().is_some_and(|building| building.wall))
        .map(|(wall, _)| (wall.id.to_uppercase(), wall.x, wall.y))
        .collect();

    let mut sprites = Vec::new();
    let mut standing = Standing::new();
    for (number, (structure, building)) in all().enumerate() {
        let (x, y) = (structure.x, structure.y);
        let foundation = building.as_ref().map_or([1, 1], |b| b.foundation);
        let [width, height] = foundation.map(|side| i16::from(side.max(1)));
        for cell in (y..y + height).flat_map(|y| (x..x + width).map(move |x| (x, y))) {
            standing.entry(cell).or_default().push(number);
        }
        let Some(building) = building else {
            artist.note(&structure.id, NOT_IN_RULES);
            continue;
        };
        if let Some(cell) = map.cell(x, y)
            && !building.invisible
        {
            sprites.extend(buildings::sprites(
                artist, structure, building, cell, &walls,
            ));
        }
    }
    (sprites, standing)
}

fn draw_vehicles(artist: &mut Artist) -> Vec<Sprite> {
    let map = artist.map;
    let ground = map.units.iter().map(|unit| (unit, false));
    let aircraft = map.aircraft.iter().map(|unit| (unit, true));
    let mut sprites = Vec::new();
    for (unit, is_aircraft) in ground.chain(aircraft) {
        let Some(look) = artist.types.vehicle(&unit.id) else {
            artist.note(&unit.id, NOT_IN_RULES);
            continue;
        };
        if let Some(cell) = map.cell(unit.x, unit.y) {
            sprites.extend(vehicles::sprites(artist, unit, &look, cell, is_aircraft));
        }
    }
    sprites
}

fn draw_infantry(artist: &mut Artist) -> Vec<Sprite> {
    let map = artist.map;
    let mut sprites = Vec::new();
    for soldier in &map.infantry {
        let Some(picture) = artist.types.soldier(&soldier.id) else {
            artist.note(&soldier.id, NOT_IN_RULES);
            continue;
        };
        if let Some(cell) = map.cell(soldier.x, soldier.y) {
            sprites.extend(infantry::sprites(artist, soldier, &picture, cell));
        }
    }
    sprites
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_game::{files, map_text, picture, write};
    use game_files::PaletteKind;
    use game_files::test_util::{TestFile, text_file, tiles_ini};
    use gfx::sprites::PaletteId;
    use gfx::terrain::{LEVEL_HEIGHT, cell_screen_center};
    use hva::test_util::build_hva;
    use ini::Ini;
    use shp::test_util::{TestFrame, build_shp, rle_frame};
    use tmp::test_util::{TestTile, build_tmp};
    use vxl::test_util::build_vxl;

    const COLOURS: &str = "[Colors]\nBlue=170,255,255\n[Alex]\nColor=Blue\n";
    const BLUE: Option<[u8; 3]> = Some([0, 0, 255]);

    struct Drawn {
        units: UnitSprites,
        frames: Vec<SpriteFrame>,
    }

    impl Drawn {
        /// The first pixel of each sprite's frame, and whether it is a shadow.
        fn pixels(&self, sprites: &[Sprite]) -> Vec<(u8, bool)> {
            sprites
                .iter()
                .map(|sprite| {
                    let frame = &self.frames[sprite.frame as usize];
                    (frame.pixels[0], sprite.shadow)
                })
                .collect()
        }
    }

    /// What a map with these sections draws, in a game with this art. Its cell (3, 4) is at
    /// level 2 and its cell (4, 3) has tile 1.
    fn draw(name: &str, mut game: Vec<TestFile>, art: &str, sections: &str) -> Drawn {
        game.push(text_file("artmd.ini", art));
        let folder = write(&format!("units-{name}"), game);
        let files = files(&folder);
        let theater = Theater::load(&files).unwrap();
        let text = map_text("TEMPERATE", "", &[], &[(4, 3, 1, 0)]) + COLOURS + sections;
        let map = MapFile::parse(text.as_bytes()).unwrap();
        let types = Types::load(&files, &Ini::parse(text.as_bytes())).unwrap();
        let mut frames = Vec::new();
        let units = UnitSprites::new(&map, &files, &theater, &types, &mut frames);
        Drawn { units, frames }
    }

    /// A model of a few voxels, wide enough that a tilt changes it, with its HVA.
    fn model(name: &str) -> Vec<TestFile> {
        let column = |index: usize| (index, vec![(0, vec![(20, 0), (21, 0)])]);
        let identity = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
        ];
        vec![
            (
                format!("{name}.vxl"),
                build_vxl([3, 3, 2], &[column(0), column(4), column(8)]),
            ),
            (
                format!("{name}.hva"),
                build_hva(name, &["body"], &[vec![identity]]),
            ),
        ]
    }

    #[test]
    fn a_building_stands_on_the_top_corner_of_its_top_cell() {
        let game = vec![picture("hut.shp", &[7, 8, 9, 10])];
        let drawn = draw(
            "building",
            game,
            "[HUT]\nFoundation=2x2\n",
            "[HUT]\n[Structures]\n0=Alex,HUT,256,3,4,0\n",
        );
        let sprites = &drawn.units.buildings;
        assert_eq!(drawn.pixels(sprites), [(9, true), (7, false)]);
        let [x, y] = cell_screen_center(3, 4, 2);
        let south = cell_screen_center(4, 5, 0);
        for sprite in sprites {
            // The canvas is 6×4 and the frame at (1, 2) of it.
            assert_eq!(sprite.top_left, [x - 3 + 1, y - 15 - 2 + 2]);
            assert_eq!(sprite.floor, Some(2 * LEVEL_HEIGHT));
            assert_eq!(sprite.palette, PaletteKind::Units as PaletteId);
        }
        assert_eq!(sprites[0].ground_rows, [south[1]; 2]);
        // The left half follows the edge that rises half a row for each column.
        assert_eq!(sprites[1].ground_rows, [south[1] - 1, south[1]]);
        assert_eq!(sprites[1].remap, BLUE);
        assert!(
            drawn.units.problems.is_empty(),
            "{:?}",
            drawn.units.problems
        );
    }

    #[test]
    fn a_body_is_cut_at_the_front_corner_of_its_foundation() {
        let wide = TestFrame {
            rect: [0, 0, 6, 1],
            flags: 3,
            data: Some(rle_frame(&[1, 2, 3, 4, 5, 6], 6)),
        };
        let game = vec![("hut.shp".to_string(), build_shp([6, 4], &[wide]))];
        let drawn = draw(
            "cut",
            game,
            "",
            "[HUT]\n[Structures]\n0=Alex,HUT,256,4,4,0\n",
        );
        let sprites = &drawn.units.buildings;
        assert_eq!(drawn.pixels(sprites), [(1, false), (4, false)]);
        let [x, y] = cell_screen_center(4, 4, 0);
        assert_eq!(
            sprites.iter().map(|s| s.top_left[0]).collect::<Vec<_>>(),
            [x - 3, x]
        );
        assert_eq!(sprites[0].ground_rows, [y - 1, y]);
        assert_eq!(sprites[1].ground_rows, [y, y - 1]);
    }

    #[test]
    fn a_damaged_building_shows_its_second_frame_and_damaged_layers() {
        let game = || {
            vec![
                picture("hut.shp", &[1, 2, 3, 4]),
                picture("fan.shp", &[5, 6]),
                picture("low.shp", &[7]),
            ]
        };
        let art = "[HUT]\nActiveAnim=FAN\nActiveAnimDamaged=FAND\nIdleAnim=LOW\nIdleAnimX=10\n\
                   IdleAnimZAdjust=5\n[FAND]\nImage=FAN\nLoopStart=1\n";
        let show = |name: &str, health: u16| {
            let lines = format!("[HUT]\n[Structures]\n0=Alex,HUT,{health},4,4,0\n");
            draw(name, game(), art, &lines)
        };
        let whole = show("whole", 128);
        let sprites = &whole.units.buildings;
        let expected = [(3, true), (1, false), (5, false), (7, false)];
        assert_eq!(whole.pixels(sprites), expected);
        let [x, y] = cell_screen_center(4, 4, 0);
        // One row nearer than the body, and at the back of the foundation.
        assert_eq!(sprites[2].ground_rows, [y, y + 1]);
        assert_eq!(sprites[3].ground_rows, [y; 2]);
        assert_eq!(sprites[3].top_left[0], x - 2 + 10);
        let hurt = show("hurt", 127);
        let expected = [(4, true), (2, false), (6, false), (7, false)];
        assert_eq!(hurt.pixels(&hurt.units.buildings), expected);
    }

    #[test]
    fn a_terrain_palette_building_has_no_owner_colour() {
        let drawn = draw(
            "terrain-palette",
            vec![picture("rock.shp", &[7]), picture("rockbb.shp", &[8])],
            "[ROCK]\nTerrainPalette=yes\nBibShape=ROCKBB\n",
            "[ROCK]\n[Structures]\n0=Nobody,ROCK,256,4,4,0\n",
        );
        let sprites = &drawn.units.buildings;
        assert_eq!(drawn.pixels(sprites), [(8, false), (7, false)], "bib first");
        for sprite in sprites {
            assert_eq!(sprite.palette, PaletteKind::Tiles as PaletteId);
            assert_eq!(sprite.remap, None);
        }
        assert!(
            drawn.units.problems.is_empty(),
            "{:?}",
            drawn.units.problems
        );
    }

    #[test]
    fn walls_join_those_of_their_type_beside_them() {
        // Two states of damage: the frame's number plus 1 is its palette index.
        let indices: Vec<u8> = (1..=64).collect();
        let drawn = draw(
            "walls",
            vec![picture("wall.shp", &indices)],
            "",
            "[WALL]\nWall=yes\n[HUT]\n[Structures]\n0=Alex,WALL,256,4,4,0\n1=Alex,wall,100,4,5,0\n\
             2=Alex,WALL,256,5,5,0\n3=Alex,WALL,256,3,6,0\n",
        );
        let bodies: Vec<u8> = drawn
            .pixels(&drawn.units.buildings)
            .into_iter()
            .filter(|(_, shadow)| !shadow)
            .map(|(index, _)| index - 1)
            .collect();
        // Up-right 1, down-right 2, down-left 4, up-left 8; damaged 16 frames on.
        assert_eq!(bodies, [4, 16 + 1 + 2, 8, 0]);
    }

    #[test]
    fn a_voxel_turret_stands_over_its_building() {
        let mut game = vec![picture("post.shp", &[7])];
        game.extend(model("gun"));
        let drawn = draw(
            "turret",
            game,
            "",
            "[POST]\nTurret=yes\nTurretAnim=GUN\nTurretAnimIsVoxel=true\nTurretAnimX=40\n\
             [Structures]\n0=Alex,POST,256,4,4,64\n",
        );
        let [body, turret] = drawn.units.buildings[..] else {
            panic!("a body and a turret");
        };
        assert!(turret.lit && !body.lit);
        assert_eq!((turret.floor, turret.remap), (None, BLUE));
        assert!(turret.top_left[0] > body.top_left[0] + 30);
        assert!(
            drawn.units.problems.is_empty(),
            "{:?}",
            drawn.units.problems
        );
    }

    #[test]
    fn invisible_buildings_are_not_drawn_and_not_missed() {
        let drawn = draw(
            "lamp",
            vec![],
            "",
            "[LAMP]\nInvisibleInGame=yes\n[Structures]\n0=Nobody,LAMP,256,4,4,0\n",
        );
        assert!(drawn.units.buildings.is_empty());
        assert!(
            drawn.units.problems.is_empty(),
            "{:?}",
            drawn.units.problems
        );
    }

    #[test]
    fn a_building_stands_on_every_cell_of_its_foundation() {
        let drawn = draw(
            "standing",
            vec![picture("hut.shp", &[7])],
            "[HUT]\nFoundation=2x1\n",
            "[HUT]\n[Structures]\n0=Alex,HUT,256,3,4,0\n1=Alex,GONE,256,4,4,0\n",
        );
        let on = |x, y| drawn.units.buildings_on(x, y).to_vec();
        assert_eq!(on(3, 4), [0]);
        assert_eq!(on(4, 4), [0, 1]);
        assert!(on(5, 4).is_empty() && on(3, 5).is_empty());
    }

    #[test]
    fn a_vehicle_leans_on_ramps_and_carries_its_turret() {
        let ramp = TestTile {
            ramp_type: 1,
            ..TestTile::plain(3)
        };
        let ini = tiles_ini(&[("Clear", "1"), ("Ramp", "1")]);
        let mut game = vec![
            text_file("temperatmd.ini", &ini),
            ("ramp01.tem".to_string(), build_tmp([1, 1], &[Some(ramp)])),
        ];
        for name in ["tank", "tanktur", "tankbarl"] {
            game.extend(model(name));
        }
        let drawn = draw(
            "vehicle",
            game,
            "[TANK]\nVoxel=yes\nTurretOffset=256\n",
            "[TANK]\nTurret=yes\n[JET]\nImage=TANK\n[Units]\n0=Alex,TANK,256,4,3,0,Guard\n\
             1=Alex,TANK,256,3,4,0,Guard\n[Aircraft]\n0=Alex,JET,256,4,3,0,Guard\n",
        );
        // Body, turret and barrel of each tank, then the aircraft.
        let sprites = &drawn.units.vehicles;
        assert_eq!(sprites.len(), 7);
        assert!(
            sprites
                .iter()
                .all(|sprite| sprite.lit && sprite.remap == BLUE)
        );
        let [on_ramp, turret] = [sprites[0], sprites[1]];
        assert_ne!(on_ramp.frame, sprites[3].frame, "the ramp tilts the model");
        assert_eq!(
            sprites[6].frame, sprites[3].frame,
            "an aircraft does not lean"
        );
        let row = cell_screen_center(4, 3, 0)[1];
        assert_eq!(on_ramp.ground_rows, [row; 2]);
        // A cell forward is up and to the right, and the turret wins where it touches the body.
        assert_eq!(turret.ground_rows, [row - 15 + 1; 2]);
        assert_eq!(
            [0, 1].map(|axis| turret.top_left[axis] - on_ramp.top_left[axis]),
            [30, -15]
        );
        // The second tank stands two levels up.
        assert_eq!(sprites[3].ground_rows, [cell_screen_center(3, 4, 0)[1]; 2]);
        assert!(
            drawn.units.problems.is_empty(),
            "{:?}",
            drawn.units.problems
        );
    }

    #[test]
    fn a_turret_the_game_has_no_model_of_is_left_out() {
        // The siege chopper is such a type.
        let drawn = draw(
            "no-turret",
            model("schp"),
            "[SCHP]\nVoxel=yes\n",
            "[SCHP]\nTurret=yes\n[Units]\n0=Alex,SCHP,256,4,4,0,Guard\n",
        );
        assert_eq!(drawn.units.vehicles.len(), 1);
        assert!(
            drawn.units.problems.is_empty(),
            "{:?}",
            drawn.units.problems
        );
    }

    #[test]
    fn a_soldier_stands_in_its_corner_with_its_shadow_split_out() {
        let body = TestFrame {
            rect: [1, 2, 2, 1],
            flags: 3,
            data: Some(rle_frame(&[20, 12], 2)),
        };
        let game = vec![("gi.shp".to_string(), build_shp([6, 4], &[body]))];
        let drawn = draw(
            "soldier",
            game,
            "[GI]\nSequence=S\nRemapable=yes\n[S]\nReady=0,1,0\n",
            "[GI]\n[Infantry]\n0=Alex,GI,256,3,4,2,Guard,0\n",
        );
        let [shadow, body] = drawn.units.infantry[..] else {
            panic!("a shadow and a body");
        };
        assert!(shadow.shadow && !body.shadow);
        assert_eq!((shadow.remap, body.remap), (None, BLUE));
        let pixels = |sprite: Sprite| drawn.frames[sprite.frame as usize].pixels.clone();
        assert_eq!((pixels(shadow), pixels(body)), (vec![0, 12], vec![20, 0]));
        let [x, y] = cell_screen_center(3, 4, 2);
        // Sub cell 2 is to the right of the centre.
        assert_eq!(body.top_left, [x + 15 - 3 + 1, y - 2 + 2]);
        assert_eq!(body.ground_rows, [cell_screen_center(3, 4, 0)[1]; 2]);
    }

    #[test]
    fn a_swimmer_is_a_picture_in_the_units_list() {
        let indices: Vec<u8> = (1..=16).collect();
        let drawn = draw(
            "swimmer",
            vec![picture("sqd.shp", &indices)],
            "[SQD]\nVoxel=no\nWalkFrames=1\n",
            "[SQD]\n[Units]\n0=Alex,SQD,256,4,4,192,Guard\n",
        );
        assert_eq!(
            drawn.pixels(&drawn.units.vehicles),
            [(10, true), (2, false)]
        );
        assert_eq!(drawn.units.vehicles[1].remap, BLUE);
    }

    #[test]
    fn what_cannot_be_drawn_is_named_once() {
        let drawn = draw(
            "problems",
            vec![picture("hut.shp", &[7]), picture("man.shp", &[7])],
            "[TANK]\nVoxel=yes\n[MAN]\nSequence=S\n[S]\nReady=9,1,1\n",
            "[HUT]\n[BARE]\n[TANK]\n[MAN]\n[Structures]\n0=Alex,gone,256,4,4,0\n\
             1=Alex,GONE,256,4,5,0\n2=Alex,BARE,256,4,4,0\n3=Nobody,HUT,256,4,4,0\n\
             [Units]\n0=Alex,TANK,256,4,4,0,Guard\n[Infantry]\n0=Alex,MAN,256,4,4,0,Guard,255\n",
        );
        assert_eq!(
            drawn.units.problems,
            [
                "BARE: no picture bare.shp",
                "GONE: not in the rules",
                "MAN: no frame 9 in man.shp",
                "TANK: no model tank.vxl",
                "house Nobody: no colour"
            ]
        );
        assert_eq!(drawn.units.buildings[0].remap, Some([128, 128, 128]));
    }
}
