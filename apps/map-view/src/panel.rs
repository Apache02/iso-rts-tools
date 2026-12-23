//! The panel on the left: the map, what of it is shown, the cell under the pointer, what is
//! missing, and the minimap.

use mapfile::IsoCell;

use crate::load::LoadedMap;
use crate::minimap::MinimapView;
use crate::scene::{Scene, Shown};
use crate::waypoints;

/// The most of the panel's height the minimap takes.
const MINIMAP_SHARE: f32 = 0.5;

/// Gives the world point pressed on the minimap.
pub fn show(
    ui: &mut egui::Ui,
    scene: &Scene,
    map: &LoadedMap,
    minimap: &mut MinimapView,
    cell: Option<&IsoCell>,
    shown: &mut Shown,
) -> Option<[f32; 2]> {
    egui::Panel::left("info")
        .default_size(220.0)
        .show(ui, |ui| {
            let height = ui.available_height() * MINIMAP_SHARE;
            let pressed = egui::Panel::bottom("minimap").show(ui, |ui| {
                let (playable, seen) = (scene.playable(), scene.seen());
                let waypoints: &[_] = if shown.waypoints {
                    &map.map.waypoints
                } else {
                    &[]
                };
                minimap.show(ui, &map.minimap, height, playable, seen, waypoints)
            });
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.heading(&map.name);
                let [_, _, width, height] = map.map.size;
                let theater = map.ground.theater.kind.id;
                ui.label(format!("{theater} {width}×{height}"));

                ui.separator();
                ui.checkbox(&mut shown.overlays, "Overlays");
                ui.checkbox(&mut shown.objects, "Trees");
                ui.checkbox(&mut shown.buildings, "Buildings");
                ui.checkbox(&mut shown.vehicles, "Vehicles");
                ui.checkbox(&mut shown.infantry, "Infantry");

                ui.separator();
                ui.checkbox(&mut shown.waypoints, "Waypoints");
                ui.checkbox(&mut shown.grid, "Grid");
                ui.checkbox(&mut shown.numbers, "Cell numbers");

                ui.separator();
                match cell {
                    Some(cell) => {
                        for line in cell_lines(map, cell) {
                            ui.label(line);
                        }
                    }
                    None => {
                        ui.weak("Point at a cell");
                    }
                }

                let warnings = warnings(map, &scene.notes);
                if !warnings.is_empty() {
                    ui.separator();
                    for line in warnings {
                        ui.colored_label(ui.visuals().warn_fg_color, line);
                    }
                }
            });
            pressed.inner
        })
        .inner
}

/// What is on a cell: its place, tile file, waypoints, terrain objects, overlay, and whose
/// buildings, vehicles and infantry.
fn cell_lines(map: &LoadedMap, cell: &IsoCell) -> Vec<String> {
    let mut lines = vec![format!("Cell {},{} level {}", cell.x, cell.y, cell.level)];
    let tile = map.ground.theater.tile_file(cell.tile, cell.x, cell.y);
    lines.push(tile.map_or_else(|| format!("tile {}", cell.tile), str::to_string));
    let waypoints = map.map.waypoints.iter();
    let here = waypoints.filter(|waypoint| (waypoint.x, waypoint.y) == (cell.x, cell.y));
    lines.extend(here.map(waypoints::name));
    let objects = &map.map.terrain_objects;
    let here = objects
        .iter()
        .filter(|object| (object.x, object.y) == (cell.x, cell.y));
    lines.extend(here.map(|object| object.name.clone()));
    if let Some(overlay) = map.map.overlay(cell.x, cell.y) {
        let name = map
            .types
            .overlay_name(overlay.number)
            .map_or_else(|| format!("overlay {}", overlay.number), str::to_string);
        lines.push(format!("{name}, frame {}", overlay.data));
    }
    let numbers = map.units.buildings_on(cell.x, cell.y).iter();
    let buildings = numbers.map(|&number| &map.map.structures[number]);
    lines.extend(buildings.map(|building| owned(&building.id, &building.owner)));
    let is_here = |x, y| (x, y) == (cell.x, cell.y);
    let vehicles = map.map.units.iter().chain(&map.map.aircraft);
    let vehicles = vehicles.filter(|unit| is_here(unit.x, unit.y));
    lines.extend(vehicles.map(|unit| owned(&unit.id, &unit.owner)));
    let infantry = map.map.infantry.iter();
    let infantry = infantry.filter(|soldier| is_here(soldier.x, soldier.y));
    lines.extend(infantry.map(|soldier| owned(&soldier.id, &soldier.owner)));
    lines
}

fn owned(id: &str, owner: &str) -> String {
    format!("{id} of {owner}")
}

fn warnings(map: &LoadedMap, notes: &[&str]) -> Vec<String> {
    let mut lines: Vec<String> = notes.iter().map(|note| note.to_string()).collect();
    if map.missing_cells > 0 {
        lines.push(format!("Cells without a picture: {}", map.missing_cells));
    }
    if map.past_catalogue > 0 {
        lines.push("The installed tile catalogue is older than this map needs".to_string());
    }
    if !map.problems.is_empty() {
        lines.push(format!(
            "Problems: {}, listed in the terminal",
            map.problems.len()
        ));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::load::Loader;
    use crate::test_game::{map_text, picture, write};
    use game_files::Places;

    fn load(name: &str, tiles: &[(i16, i16, i32, u8)]) -> LoadedMap {
        let folder = write(
            &format!("panel-{name}"),
            vec![picture("tree05.tem", &[7]), picture("ore.shp", &[7, 8])],
        );
        let path = folder.path().join("a.map");
        let text = map_text("TEMPERATE", "4003=TREE05", &[(3, 4, 0, 0)], tiles);
        std::fs::write(&path, text).unwrap();
        let places = Places {
            flag: Some(folder.path().to_path_buf()),
            working_dir: folder.path().to_path_buf(),
            vera_dir: None,
        };
        Loader::new(places).load(&path).unwrap()
    }

    #[test]
    fn a_cell_is_described_with_what_stands_on_it() {
        let map = load("cell", &[]);
        let lines = |x, y| cell_lines(&map, map.map.cell(x, y).unwrap());
        assert_eq!(
            lines(3, 4),
            ["Cell 3,4 level 2", "clear01.tem", "TREE05", "ORE, frame 0"]
        );
        assert_eq!(lines(4, 3), ["Cell 4,3 level 0", "clear01.tem"]);
    }

    #[test]
    fn a_cell_names_its_units_and_their_owners() {
        let folder = write("panel-units", vec![]);
        let path = folder.path().join("a.map");
        let text = map_text("TEMPERATE", "", &[], &[])
            + "[Waypoints]\n1=4004\n98=4004\n[Structures]\n0=Neutral,HUT,256,4,4,0\n\
               [Units]\n0=Alex,TANK,256,4,4,0,Guard\n\
               [Aircraft]\n0=Alex,JET,256,4,4,0,Guard\n\
               [Infantry]\n0=Alex,GI,256,4,4,2,Guard,0\n1=Alex,GI,256,4,5,2,Guard,0\n";
        std::fs::write(&path, text).unwrap();
        let places = Places {
            flag: Some(folder.path().to_path_buf()),
            working_dir: folder.path().to_path_buf(),
            vera_dir: None,
        };
        let map = Loader::new(places).load(&path).unwrap();
        assert_eq!(
            cell_lines(&map, map.map.cell(4, 4).unwrap())[2..],
            [
                "Start of player 2",
                "Waypoint 98",
                "HUT of Neutral",
                "TANK of Alex",
                "JET of Alex",
                "GI of Alex"
            ]
        );
    }

    #[test]
    fn a_map_newer_than_the_installed_tiles_says_so() {
        assert!(warnings(&load("whole", &[]), &[]).is_empty());
        let map = load("newer", &[(4, 3, 900, 0)]);
        assert_eq!(
            warnings(&map, &["note"]),
            [
                "note",
                "Cells without a picture: 1",
                "The installed tile catalogue is older than this map needs",
                "Problems: 1, listed in the terminal"
            ]
        );
    }
}
