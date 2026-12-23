use mapfile::test_util::{encode_iso, encode_overlays, encode_pack, pack_body};
use mapfile::{
    FALLBACK_COLOUR, Infantry, IsoCell, LEVEL_SHADE, MapFile, NO_OVERLAY, OVERLAY_GRID, Overlay,
    Structure, TerrainObject, TileSets, Unit, Waypoint, cell_colour,
};

const MAP_SECTION: &str = "[Map]\nSize=0,0,50,50\nLocalSize=2,4,46,44\nTheater=NEWURBAN\n";

fn map_text(pack_body: &str) -> String {
    format!("{MAP_SECTION}\n[IsoMapPack5]\n{pack_body}\n[Basic]\nName=test\n")
}

fn cell(x: i16, y: i16, tile: u16, level: u8) -> IsoCell {
    IsoCell {
        x,
        y,
        tile,
        subtile: 0,
        level,
    }
}

#[test]
fn reads_size_theater_and_cells() {
    let text = map_text(&encode_iso(&[(5, 46, 3, 0), (4, 47, 7, 2), (6, 47, 0, 1)]));
    let map = MapFile::parse(text.as_bytes()).unwrap();
    assert_eq!(map.size, [0, 0, 50, 50]);
    assert_eq!(map.local_size, [2, 4, 46, 44]);
    assert_eq!(map.theater, "NEWURBAN");
    assert_eq!(map.cell(5, 46), Some(&cell(5, 46, 3, 0)));
    assert_eq!(map.cell(4, 47), Some(&cell(4, 47, 7, 2)));
    assert_eq!(map.cell(6, 47), Some(&cell(6, 47, 0, 1)));
}

#[test]
fn clear_tile_becomes_zero() {
    let text = map_text(&encode_iso(&[(1, 50, 65535, 3)]));
    let map = MapFile::parse(text.as_bytes()).unwrap();
    assert_eq!(map.cell(1, 50), Some(&cell(1, 50, 0, 3)));
}

#[test]
fn out_of_range_tile_becomes_clear_ground() {
    let text = map_text(&encode_iso(&[(1, 50, -1, 1), (2, 50, 70_000, 1)]));
    let map = MapFile::parse(text.as_bytes()).unwrap();
    assert_eq!(map.cell(1, 50), Some(&cell(1, 50, 0, 1)));
    assert_eq!(map.cell(2, 50), Some(&cell(2, 50, 0, 1)));
}

#[test]
fn later_record_wins() {
    let text = map_text(&encode_iso(&[(3, 49, 1, 1), (2, 49, 1, 0), (3, 49, 1, 4)]));
    let map = MapFile::parse(text.as_bytes()).unwrap();
    assert_eq!(map.cell(2, 49), Some(&cell(2, 49, 1, 0)));
    assert_eq!(map.cell(3, 49), Some(&cell(3, 49, 1, 4)));
}

#[test]
fn cells_missing_from_the_pack_are_clear_ground() {
    // Editors may store only the cells that differ from flat clear ground.
    let map = small_map(&[(3, 4, 7, 2)]);
    // Width 4, height 3: six rows, alternately 4 and 3 cells.
    assert_eq!(map.cells.len(), 21);
    assert_eq!(map.cell(3, 4), Some(&cell(3, 4, 7, 2)));
    assert_eq!(map.cell(1, 4), Some(&cell(1, 4, 0, 0)));
    assert_eq!(map.cell(5, 3), Some(&cell(5, 3, 0, 0)));
    // Outside the map's diamond grid.
    assert_eq!(map.cell(1, 1), None);
}

#[test]
fn cells_stay_sorted_by_row_then_column() {
    let map = small_map(&[]);
    let keys: Vec<(i16, i16)> = map.cells.iter().map(|c| (c.y, c.x)).collect();
    let mut sorted = keys.clone();
    sorted.sort();
    assert_eq!(keys, sorted);
}

#[test]
fn oversized_map_is_an_error() {
    let text = format!(
        "[Map]\nSize=0,0,100000,100000\nLocalSize=0,0,1,1\nTheater=T\n[IsoMapPack5]\n{}\n",
        encode_iso(&[])
    );
    let error = MapFile::parse(text.as_bytes()).unwrap_err();
    assert_eq!(error.section, "Map");
}

#[test]
fn missing_pack_is_an_error() {
    let error = MapFile::parse(MAP_SECTION.as_bytes()).unwrap_err();
    assert_eq!(error.section, "IsoMapPack5");
}

#[test]
fn missing_map_section_is_an_error() {
    let text = format!("[IsoMapPack5]\n{}\n", encode_iso(&[(1, 1, 0, 0)]));
    let error = MapFile::parse(text.as_bytes()).unwrap_err();
    assert_eq!(error.section, "Map");
}

#[test]
fn bad_key_or_base64_is_an_error() {
    let bad_key = map_text("x=AAAA");
    assert_eq!(
        MapFile::parse(bad_key.as_bytes()).unwrap_err().section,
        "IsoMapPack5"
    );
    let bad_base64 = map_text("1=!!!!");
    assert_eq!(
        MapFile::parse(bad_base64.as_bytes()).unwrap_err().section,
        "IsoMapPack5"
    );
}

#[test]
fn bytes_after_the_last_whole_record_are_ignored() {
    // Editors pad the last block; the game reads whole records only.
    let mut raw = vec![0u8; 15];
    raw[..2].copy_from_slice(&3i16.to_le_bytes());
    raw[2..4].copy_from_slice(&4i16.to_le_bytes());
    raw[4..8].copy_from_slice(&7i32.to_le_bytes());
    let text = format!(
        "[Map]\nSize=0,0,4,3\nLocalSize=1,1,2,1\nTheater=T\n[IsoMapPack5]\n{}\n",
        pack_body(&raw)
    );
    let map = MapFile::parse(text.as_bytes()).unwrap();
    assert_eq!(map.cell(3, 4), Some(&cell(3, 4, 7, 0)));
}

#[test]
fn truncated_block_header_is_an_error() {
    let body = pack_body(&[0u8; 22]);
    // Cut the base64 so that the decoded bytes end inside a block.
    let short = &body[..body.len() - 8];
    let text = map_text(short);
    assert!(MapFile::parse(text.as_bytes()).is_err());
}

/// A map of `Size=0,0,4,3` with `LocalSize=1,1,2,1` and the given cells.
fn small_map(cells: &[(i16, i16, i32, u8)]) -> MapFile {
    let text = format!(
        "[Map]\nSize=0,0,4,3\nLocalSize=1,1,2,1\nTheater=T\n[IsoMapPack5]\n{}\n",
        encode_iso(cells)
    );
    MapFile::parse(text.as_bytes()).unwrap()
}

/// The 4×3 map of `small_map` with the given extra sections (text after `[IsoMapPack5]`).
fn map_with_sections(sections: &str) -> MapFile {
    let text = format!(
        "[Map]\nSize=0,0,4,3\nLocalSize=1,1,2,1\nTheater=T\n[IsoMapPack5]\n{}\n{sections}",
        encode_iso(&[])
    );
    MapFile::parse(text.as_bytes()).unwrap()
}

/// `[OverlayPack]` and `[OverlayDataPack]` sections holding `entries` `(x, y, number, data)`.
fn overlay_sections(entries: &[(i16, i16, u8, u8)]) -> String {
    let (numbers, data) = encode_overlays(entries);
    format!("[OverlayPack]\n{numbers}\n[OverlayDataPack]\n{data}\n")
}

#[test]
fn overlays_are_read_with_their_data() {
    let map = map_with_sections(&overlay_sections(&[(3, 4, 102, 7), (4, 3, 27, 11)]));
    let overlay = |x, y, number, data| Overlay { x, y, number, data };
    assert_eq!(
        map.overlays,
        vec![overlay(4, 3, 27, 11), overlay(3, 4, 102, 7)]
    );
    assert_eq!(map.overlay(3, 4).unwrap().data, 7);
    assert_eq!(map.overlay(4, 4), None);
    assert_eq!(map.overlay_error, None);
    assert_eq!(map.skipped_overlays, 0);
}

#[test]
fn map_without_overlay_sections_has_none() {
    let map = map_with_sections("");
    assert!(map.overlays.is_empty());
    assert_eq!(map.overlay_error, None);
}

#[test]
fn empty_overlay_sections_have_none() {
    // A map written by hand may leave the sections empty.
    let map = map_with_sections("[OverlayPack]\n[OverlayDataPack]\n");
    assert!(map.overlays.is_empty());
    assert_eq!(map.overlay_error, None);
}

#[test]
fn empty_data_pack_means_data_zero() {
    let (numbers, _) = encode_overlays(&[(3, 4, 5, 9)]);
    let map = map_with_sections(&format!("[OverlayPack]\n{numbers}\n[OverlayDataPack]\n"));
    assert_eq!(map.overlay(3, 4).unwrap().data, 0);
    assert_eq!(map.overlay_error, None);
}

#[test]
fn missing_data_pack_means_data_zero() {
    let (numbers, _) = encode_overlays(&[(3, 4, 5, 9)]);
    let map = map_with_sections(&format!("[OverlayPack]\n{numbers}\n"));
    assert_eq!(map.overlay(3, 4).unwrap().data, 0);
}

#[test]
fn overlay_off_the_map_is_skipped() {
    let map = map_with_sections(&overlay_sections(&[(3, 4, 1, 0), (500, 500, 1, 0)]));
    assert_eq!(map.overlays.len(), 1);
    assert_eq!(map.skipped_overlays, 1);
}

#[test]
fn broken_overlay_pack_is_reported_not_fatal() {
    let map = map_with_sections("[OverlayPack]\n1=AAAA\n");
    assert!(map.overlays.is_empty());
    let error = map.overlay_error.unwrap();
    assert!(error.contains("OverlayPack"), "{error}");
}

#[test]
fn short_overlay_pack_is_reported() {
    let packed = encode_pack(&[NO_OVERLAY; 8192]);
    let map = map_with_sections(&format!("[OverlayPack]\n{packed}\n"));
    assert!(map.overlays.is_empty());
    assert!(map.overlay_error.is_some());
}

#[test]
fn overlay_grid_is_row_major() {
    // A cell's index in the 512×512 grid is y * 512 + x.
    let mut numbers = vec![NO_OVERLAY; OVERLAY_GRID * OVERLAY_GRID];
    numbers[4 * OVERLAY_GRID + 3] = 9;
    let map = map_with_sections(&format!("[OverlayPack]\n{}\n", encode_pack(&numbers)));
    assert_eq!(map.overlay(3, 4).unwrap().number, 9);
}

/// The 4×3 map of `small_map` with a `[Terrain]` section of the given lines.
fn map_with_terrain(lines: &str) -> MapFile {
    let text = format!(
        "[Map]\nSize=0,0,4,3\nLocalSize=1,1,2,1\nTheater=T\n[IsoMapPack5]\n{}\n[Terrain]\n{lines}\n",
        encode_iso(&[])
    );
    MapFile::parse(text.as_bytes()).unwrap()
}

fn object(x: i16, y: i16, name: &str) -> TerrainObject {
    TerrainObject {
        x,
        y,
        name: name.into(),
    }
}

#[test]
fn terrain_objects_are_read_by_cell_number() {
    // The cell number is y * 1000 + x.
    let map = map_with_terrain("4003=TREE05");
    assert_eq!(map.terrain_objects, vec![object(3, 4, "TREE05")]);
    assert_eq!(map.skipped_terrain, 0);
}

#[test]
fn terrain_objects_are_sorted_by_row_then_column() {
    let map = map_with_terrain("4005=B\n3004=A\n4003=C");
    assert_eq!(
        map.terrain_objects,
        vec![object(4, 3, "A"), object(3, 4, "C"), object(5, 4, "B")]
    );
}

#[test]
fn bad_terrain_entries_are_skipped_and_counted() {
    // Not a number, negative, off the map's grid, no name.
    let map = map_with_terrain("abc=TREE01\n-5=TREE01\n1001=TREE01\n4003=");
    assert!(map.terrain_objects.is_empty());
    assert_eq!(map.skipped_terrain, 4);
}

fn waypoint(number: u16, x: i16, y: i16, player: Option<u8>) -> Waypoint {
    Waypoint {
        number,
        x,
        y,
        player,
    }
}

#[test]
fn the_first_eight_waypoints_are_where_players_start() {
    let waypoints = "[Waypoints]\n98=4005\n8=4005\n1=4003\n0=3004\n7=4004\n";
    let expected = [
        waypoint(0, 4, 3, Some(1)),
        waypoint(1, 3, 4, Some(2)),
        waypoint(7, 4, 4, Some(8)),
        waypoint(8, 5, 4, None),
        waypoint(98, 5, 4, None),
    ];
    for basic in ["", "[Basic]\nMultiplayerOnly=1\n"] {
        let map = map_with_terrain(&format!("\n{basic}{waypoints}"));
        assert_eq!(map.waypoints, expected);
        assert_eq!(map.skipped_waypoints, 0);
    }
}

#[test]
fn nobody_starts_at_the_waypoints_of_a_campaign_map() {
    for no in ["0", "no", "False"] {
        let sections = format!("\n[Basic]\nMultiplayerOnly={no}\n[Waypoints]\n0=4003\n");
        let map = map_with_terrain(&sections);
        assert_eq!(map.waypoints, [waypoint(0, 3, 4, None)], "{no}");
    }
}

#[test]
fn bad_waypoints_are_skipped_and_counted() {
    // Off the map's grid, no cell number, no number.
    let map = map_with_terrain("\n[Waypoints]\n0=1001\n1=x\ny=4003\n2=4003\n");
    assert_eq!(map.waypoints, [waypoint(2, 3, 4, Some(3))]);
    assert_eq!(map.skipped_waypoints, 3);
}

#[test]
fn map_without_terrain_has_no_objects() {
    let map = small_map(&[]);
    assert!(map.terrain_objects.is_empty());
    assert_eq!(map.skipped_terrain, 0);
}

#[test]
fn local_corners_are_the_playable_area_cells() {
    // Rect column 2..=5 and row 2..=3 with width 4: x = (column + row) / 2 + 1, y = x - column + 3.
    assert_eq!(small_map(&[]).local_corners(), [[3, 4], [5, 3]]);
}

#[test]
fn changing_local_size_moves_the_corners() {
    // Maps can resize the playable area during play; the corners follow `local_size`.
    let mut map = small_map(&[]);
    map.local_size = [0, 1, 3, 1];
    assert_eq!(map.local_corners(), [[2, 5], [5, 3]]);
}

#[test]
fn tile_set_colours() {
    let ini = b"[TileSet0000]\nTilesInSet=1\nLowRadarColor=10,20,30\n\
                [TileSet0001]\nTilesInSet=0\nLowRadarColor=9,9,9\n\
                [TileSet0002]\nTilesInSet=3\nLowRadarColor = 1, 2, 3\n";
    let sets = TileSets::parse(ini);
    assert_eq!(sets.colour(0), Some([10, 20, 30]));
    for tile in 1..=3 {
        assert_eq!(sets.colour(tile), Some([1, 2, 3]));
    }
    assert_eq!(sets.colour(4), None);
}

#[test]
fn locate_counts_through_sets() {
    let sets = TileSets::parse(
        b"[TileSet0000]\nTilesInSet=1\n[TileSet0001]\nTilesInSet=0\n[TileSet0002]\nTilesInSet=3\n",
    );
    assert_eq!(sets.len(), 3);
    assert_eq!(sets.locate(0), Some((0, 0)));
    assert_eq!(sets.locate(1), Some((2, 0)));
    assert_eq!(sets.locate(3), Some((2, 2)));
    assert_eq!(sets.locate(4), None);
    assert_eq!(sets.tiles_in_set(2), 3);
    assert_eq!(sets.tiles_in_set(9), 0);
}

#[test]
fn non_numeric_tiles_in_set_counts_as_zero() {
    // The game reads `TilesInSet = o` (a letter) as 0; a real theater INI has one.
    let sets = TileSets::parse(
        b"[TileSet0000]\nTilesInSet=2\n[TileSet0001]\nTilesInSet = o\n[TileSet0002]\nTilesInSet=1\n",
    );
    assert_eq!(sets.tiles_in_set(1), 0);
    assert_eq!(sets.locate(2), Some((2, 0)));
}

#[test]
fn huge_tile_counts_do_not_overflow() {
    // The second set's end would pass u32::MAX.
    let sets =
        TileSets::parse(b"[TileSet0000]\nTilesInSet=1\n[TileSet0001]\nTilesInSet=4294967295\n");
    assert_eq!(sets.locate(7), Some((1, 6)));
    assert_eq!(sets.colour(u16::MAX), None);
}

#[test]
fn file_name_is_kept() {
    let sets = TileSets::parse(
        b"[TileSet0000]\nFileName = Cliff \nTilesInSet=1\n[TileSet0001]\nTilesInSet=1\n",
    );
    assert_eq!(sets.file_name(0), Some("Cliff"));
    assert_eq!(sets.file_name(1), None);
    assert_eq!(sets.file_name(2), None);
}

#[test]
fn bridge_sets_come_from_general() {
    let sets = TileSets::parse(
        b"[General]\nBridgeSet = 1\nWoodBridgeSet = 2 ;7\n;TrainBridgeSet = 0\n\
          [TileSet0000]\nTilesInSet=2\n[TileSet0001]\nTilesInSet=3\n[TileSet0002]\nTilesInSet=1\n",
    );
    let bridges: Vec<u16> = (0..7).filter(|&tile| sets.is_bridge(tile)).collect();
    // Set 1 holds tiles 2..5, set 2 tile 5; set 0 (commented out as the train bridge) is not one.
    assert_eq!(bridges, vec![2, 3, 4, 5]);
}

#[test]
fn catalogue_without_general_has_no_bridges() {
    let sets = TileSets::parse(b"[TileSet0000]\nTilesInSet=2\n");
    assert!(!sets.is_bridge(0));
}

#[test]
fn set_name_is_kept() {
    let sets = TileSets::parse(
        b"[TileSet0000]\nSetName = Grass Bridges \nTilesInSet=1\n[TileSet0001]\nTilesInSet=1\n",
    );
    assert_eq!(sets.set_name(0), Some("Grass Bridges"));
    assert_eq!(sets.set_name(1), None);
    assert_eq!(sets.set_name(2), None);
}

#[test]
fn cell_colour_fallback_and_height() {
    let sets = TileSets::parse(b"[TileSet0000]\nTilesInSet=1\nLowRadarColor=10,20,250\n");
    assert_eq!(cell_colour(Some(&sets), &cell(0, 0, 5, 0)), FALLBACK_COLOUR);
    assert_eq!(cell_colour(None, &cell(0, 0, 0, 0)), FALLBACK_COLOUR);
    let shade = 2 * LEVEL_SHADE;
    assert_eq!(
        cell_colour(Some(&sets), &cell(0, 0, 0, 2)),
        [10 + shade, 20 + shade, 255]
    );
}

/// The 4×3 map of `small_map` with a `[Structures]` section of the given lines.
fn map_with_structures(lines: &str) -> MapFile {
    map_with_sections(&format!("[Structures]\n{lines}\n"))
}

fn structure(owner: &str, id: &str, health: u16, x: i16, y: i16, facing: u8) -> Structure {
    Structure {
        owner: owner.into(),
        id: id.into(),
        health,
        x,
        y,
        facing,
    }
}

#[test]
fn structures_are_read() {
    let map = map_with_structures("0=Neutral,CABHUT,256,3,4,64,None,0,0,1,0,0,None,None,None,0,0");
    assert_eq!(
        map.structures,
        vec![structure("Neutral", "CABHUT", 256, 3, 4, 64)]
    );
    assert_eq!(map.skipped_structures, 0);
}

#[test]
fn structures_are_sorted_by_row_then_column() {
    let map = map_with_structures("0=A,X,256,5,4,0\n1=B,Y,256,4,3,0\n2=C,Z,256,3,4,0");
    let cells: Vec<(i16, i16)> = map.structures.iter().map(|s| (s.x, s.y)).collect();
    assert_eq!(cells, vec![(4, 3), (3, 4), (5, 4)]);
}

#[test]
fn malformed_structures_are_skipped_and_counted() {
    // Too few fields, x not a number, health above 256, no id.
    let map = map_with_structures(
        "0=Neutral,CABHUT,256,3\n1=Neutral,CABHUT,256,x,4,0\n2=Neutral,CABHUT,300,3,4,0\n3=Neutral,,256,3,4,0",
    );
    assert!(map.structures.is_empty());
    assert_eq!(map.skipped_structures, 4);
}

#[test]
fn structure_off_the_map_is_skipped() {
    let map = map_with_structures("0=Neutral,CABHUT,256,1,1,0");
    assert!(map.structures.is_empty());
    assert_eq!(map.skipped_structures, 1);
}

fn unit(owner: &str, id: &str, health: u16, x: i16, y: i16, facing: u8) -> Unit {
    Unit {
        owner: owner.into(),
        id: id.into(),
        health,
        x,
        y,
        facing,
        mission: "Guard".into(),
    }
}

#[test]
fn a_vehicle_keeps_its_mission() {
    let map = map_with_sections(
        "[Units]\n0=Russians,HARV,256,4,3,128,Harvest,None,0,-1,0,-1,0,0\n1=Russians,HTNK,256,3,4,0\n",
    );
    let missions: Vec<&str> = map.units.iter().map(|unit| unit.mission.as_str()).collect();
    // Sorted by row: the tank, a row lower, has no mission written.
    assert_eq!(missions, ["Harvest", ""]);
}

#[test]
fn units_are_read() {
    let map = map_with_sections(
        "[Units]\n0=Neutral,AMCV,256,4,3,128,Guard,None,0,-1,0,-1,0,0\n1=Russians,HTNK,128,3,4,32,Guard,None,0,-1,0,-1,0,0\n",
    );
    assert_eq!(
        map.units,
        vec![
            unit("Neutral", "AMCV", 256, 4, 3, 128),
            unit("Russians", "HTNK", 128, 3, 4, 32)
        ]
    );
    assert_eq!(map.skipped_units, 0);
}

#[test]
fn malformed_units_are_skipped_and_counted() {
    let map = map_with_sections(
        "[Units]\n0=Neutral,HTNK,256,3\n1=Neutral,HTNK,999,3,4,0\n2=,HTNK,256,3,4,0\n3=Neutral,HTNK,256,3,4,300\n",
    );
    assert!(map.units.is_empty());
    assert_eq!(map.skipped_units, 4);
}

#[test]
fn units_off_the_map_are_skipped() {
    let map = map_with_sections("[Units]\n0=Neutral,HTNK,256,1,1,0\n");
    assert!(map.units.is_empty());
    assert_eq!(map.skipped_units, 1);
}

#[test]
fn aircraft_are_read_like_units() {
    let map = map_with_sections(
        "[Aircraft]\n0=Neutral,ORCA,256,4,3,64,Guard,None,0,0,1,0\n1=Neutral,ORCA,256,1,1,0\n",
    );
    assert_eq!(map.aircraft, [unit("Neutral", "ORCA", 256, 4, 3, 64)]);
    assert_eq!(map.skipped_aircraft, 1);
    assert!(map.units.is_empty());
}

fn soldier(owner: &str, id: &str, x: i16, y: i16, sub_cell: u8, facing: u8) -> Infantry {
    Infantry {
        owner: owner.into(),
        id: id.into(),
        health: 256,
        x,
        y,
        sub_cell,
        facing,
    }
}

#[test]
fn infantry_is_read() {
    let map = map_with_sections(
        "[Infantry]\n0=Neutral,CCOMAND,256,4,3,4,Guard,96,None,0,-1,0,0,0\n1=Russians,E1,256,4,3,2,Guard,160,None,0,-1,0,0,0\n2=Neutral,DESO,256,3,4,0,Guard,0,None,0,-1,0,0,0\n",
    );
    assert_eq!(
        map.infantry,
        vec![
            soldier("Russians", "E1", 4, 3, 2, 160),
            soldier("Neutral", "CCOMAND", 4, 3, 4, 96),
            soldier("Neutral", "DESO", 3, 4, 0, 0),
        ]
    );
    assert_eq!((map.skipped_infantry, map.reset_sub_cells), (0, 0));
}

#[test]
fn malformed_infantry_is_skipped_and_counted() {
    let map = map_with_sections(
        "[Infantry]\n0=Neutral,E1,256,4,3,2,Guard\n1=Neutral,E1,999,4,3,2,Guard,0\n2=,E1,256,4,3,2,Guard,0\n3=Neutral,E1,256,4,3,2,Guard,300\n4=Neutral,E1,256,4,3,x,Guard,0\n",
    );
    assert!(map.infantry.is_empty());
    assert_eq!(map.skipped_infantry, 5);
}

#[test]
fn infantry_off_the_map_is_skipped() {
    let map = map_with_sections("[Infantry]\n0=Neutral,E1,256,1,1,2,Guard,0\n");
    assert!(map.infantry.is_empty());
    assert_eq!(map.skipped_infantry, 1);
}

#[test]
fn a_sub_cell_past_4_is_read_as_centre_and_counted() {
    let map = map_with_sections("[Infantry]\n0=Neutral,E1,256,4,3,7,Guard,0\n");
    assert_eq!(map.infantry, vec![soldier("Neutral", "E1", 4, 3, 0, 0)]);
    assert_eq!(map.reset_sub_cells, 1);
}

#[test]
fn map_without_infantry_has_none() {
    let map = small_map(&[]);
    assert!(map.infantry.is_empty());
    assert_eq!((map.skipped_infantry, map.reset_sub_cells), (0, 0));
}

#[test]
fn map_without_units_has_none() {
    let map = small_map(&[]);
    assert!(map.units.is_empty());
    assert_eq!(map.skipped_units, 0);
}

#[test]
fn map_without_structures_has_none() {
    let map = small_map(&[]);
    assert!(map.structures.is_empty());
    assert_eq!(map.skipped_structures, 0);
}
