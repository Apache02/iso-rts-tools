//! The minimap: the whole map in the colours the game's radar has for it, at level 0.
//!
//! A cell `(x, y)` takes two pixels side by side at column `x - y` and row `x + y`. The rows of
//! odd and even cells lie one column apart, so neighbours meet without holes.

use game_files::{Theater, Types};
use gfx::border::BORDER_COLOUR;
use gfx::terrain::{CELL_HEIGHT, CELL_WIDTH};
use mapfile::{IsoCell, MapFile, Waypoint};

use crate::artist::NO_COLOUR;
use crate::camera::Bounds;
use crate::waypoints;

/// World pixels a pixel of the image covers.
const PIXEL: [i32; 2] = [CELL_WIDTH / 2, CELL_HEIGHT / 2];
const EMPTY: [u8; 4] = [0, 0, 0, u8::MAX];

const PLAYABLE_OUTLINE: egui::Stroke = egui::Stroke {
    width: 1.0,
    color: egui::Color32::from_rgb(BORDER_COLOUR[0], BORDER_COLOUR[1], BORDER_COLOUR[2]),
};
const SEEN_OUTLINE: egui::Stroke = egui::Stroke {
    width: 1.0,
    color: egui::Color32::WHITE,
};

/// The picture of a map.
pub struct Minimap {
    /// Width and height in pixels.
    size: [usize; 2],
    /// RGBA, row by row.
    rgba: Vec<u8>,
    /// The part of the world it shows.
    area: Bounds,
}

impl Minimap {
    pub fn new(map: &MapFile, theater: &Theater, types: &Types) -> Minimap {
        let mut image = Minimap::empty(map);
        for cell in &map.cells {
            image.paint(cell.x, cell.y, tile_colours(theater, cell));
        }
        let mut paint = |x, y, colour| image.paint(x, y, [colour; 2]);
        for object in &map.terrain_objects {
            if let Some(colour) = types.radar_colour(&object.name) {
                paint(object.x, object.y, colour);
            }
        }
        for overlay in &map.overlays {
            let name = types.overlay_name(overlay.number);
            if let Some(colour) = name.and_then(|name| types.radar_colour(name)) {
                paint(overlay.x, overlay.y, colour);
            }
        }
        let owner = |house: &str| types.house_colour(house).unwrap_or(NO_COLOUR);
        for structure in &map.structures {
            if let Some(building) = types.building(theater.kind, &structure.id)
                && types.is_on_radar(&structure.id)
            {
                let colour = owner(&structure.owner);
                let [width, height] = building.foundation.map(|side| i16::from(side.max(1)));
                for y in 0..height {
                    for x in 0..width {
                        let [x, y] = [structure.x.saturating_add(x), structure.y.saturating_add(y)];
                        paint(x, y, colour);
                    }
                }
            }
        }
        for unit in map.units.iter().chain(&map.aircraft) {
            if types.is_on_radar(&unit.id) {
                paint(unit.x, unit.y, owner(&unit.owner));
            }
        }
        for soldier in &map.infantry {
            if types.is_on_radar(&soldier.id) {
                paint(soldier.x, soldier.y, owner(&soldier.owner));
            }
        }
        image
    }

    /// The black image of a map. Its sides run through the centres of the outermost cells, as
    /// beyond them every other row would stick out.
    fn empty(map: &MapFile) -> Minimap {
        let cells = map.cells.iter();
        let mut area = Bounds::around_cells(cells.map(|cell| [cell.x.into(), cell.y.into()]));
        let half_row = PIXEL[1] as f32 / 2.0;
        area.min[1] -= half_row;
        area.max[1] += half_row;
        let size = [0, 1]
            .map(|axis| ((area.max[axis] - area.min[axis]) / PIXEL[axis] as f32).round() as usize);
        Minimap {
            size,
            rgba: EMPTY.repeat(size[0] * size[1]),
            area,
        }
    }

    /// Gives a cell its left and right colour; what lies outside the image is left out.
    fn paint(&mut self, x: i16, y: i16, colours: [[u8; 3]; 2]) {
        let (x, y) = (i32::from(x), i32::from(y));
        let first_column = self.area.min[0] as i32 / PIXEL[0];
        // The first row's centres lie half a row below the top.
        let first_row = (self.area.min[1] / PIXEL[1] as f32).ceil() as i32;
        let row = usize::try_from(x + y - first_row).ok();
        let Some(row) = row.filter(|&row| row < self.size[1]) else {
            return;
        };
        for (column, [r, g, b]) in (x - y - 1 - first_column..).zip(colours) {
            if let Ok(column) = usize::try_from(column)
                && column < self.size[0]
            {
                let at = (row * self.size[0] + column) * EMPTY.len();
                self.rgba[at..at + EMPTY.len()].copy_from_slice(&[r, g, b, u8::MAX]);
            }
        }
    }

    /// The largest size of the minimap within `room` that keeps the map's proportions.
    fn fitted(&self, room: egui::Vec2) -> egui::Vec2 {
        let [width, height] =
            [0, 1].map(|axis| (self.area.max[axis] - self.area.min[axis]).max(1.0));
        egui::vec2(width, height) * (room.x / width).min(room.y / height).max(0.0)
    }

    /// Where a minimap drawn at `rect` shows a world point.
    fn to_screen(&self, rect: egui::Rect, world: [f32; 2]) -> egui::Pos2 {
        let part = |axis: usize| {
            (world[axis] - self.area.min[axis]) / (self.area.max[axis] - self.area.min[axis])
        };
        rect.lerp_inside(egui::vec2(part(0), part(1)))
    }

    /// The world point a minimap drawn at `rect` shows at `point`.
    fn to_world(&self, rect: egui::Rect, point: egui::Pos2) -> [f32; 2] {
        let part = (point - rect.min) / rect.size();
        let world = |axis: usize, part: f32| {
            self.area.min[axis] + part * (self.area.max[axis] - self.area.min[axis])
        };
        [world(0, part.x), world(1, part.y)]
    }
}

/// The left and right colour of a cell's tile.
fn tile_colours(theater: &Theater, cell: &IsoCell) -> [[u8; 3]; 2] {
    let tile = theater
        .variant_for(cell.tile, cell.x, cell.y)
        .and_then(|variant| theater.variants(cell.tile).get(variant))
        .and_then(|template| template.blocks.get(usize::from(cell.subtile))?.as_ref());
    tile.map_or_else(
        || [mapfile::cell_colour(Some(&theater.sets), cell); 2],
        |tile| [tile.radar_left, tile.radar_right],
    )
}

/// The minimap in the panel. It keeps the image of one map on the graphics card.
#[derive(Default)]
pub struct MinimapView {
    texture: Option<egui::TextureHandle>,
}

impl MinimapView {
    /// Shows the minimap as wide as `ui` and at most `max_height` high, with outlines around the
    /// `playable` part of the world and the part `seen` in the window, and with the players'
    /// starts among `waypoints` marked. Gives the world point the left button is held on.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        minimap: &Minimap,
        max_height: f32,
        playable: Bounds,
        seen: Bounds,
        waypoints: &[Waypoint],
    ) -> Option<[f32; 2]> {
        if minimap.rgba.is_empty() {
            return None;
        }
        let texture = self.texture.get_or_insert_with(|| {
            let image = egui::ColorImage::from_rgba_unmultiplied(minimap.size, &minimap.rgba);
            ui.ctx()
                .load_texture("minimap", image, egui::TextureOptions::LINEAR)
        });
        let size = minimap.fitted(egui::vec2(ui.available_width(), max_height));
        let row = egui::vec2(ui.available_width(), size.y);
        let (row, _) = ui.allocate_exact_size(row, egui::Sense::hover());
        let rect = egui::Rect::from_center_size(row.center(), size);
        let sense = egui::Sense::click_and_drag();
        let response = ui.interact(rect, egui::Id::unique("minimap"), sense);

        let painter = ui.painter_at(rect);
        let whole = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        painter.image(texture.id(), rect, whole, egui::Color32::WHITE);
        for waypoint in waypoints {
            if let Some(player) = waypoint.player {
                let at = minimap.to_screen(rect, waypoints::on_minimap(waypoint));
                waypoints::mark_small(&painter, at, player);
            }
        }
        for (part, stroke) in [(playable, PLAYABLE_OUTLINE), (seen, SEEN_OUTLINE)] {
            let [min, max] = [part.min, part.max].map(|corner| minimap.to_screen(rect, corner));
            // Sides beyond the map show at its edge.
            let part = egui::Rect::from_min_max(min, max).intersect(rect);
            painter.rect_stroke(part, 0.0, stroke, egui::StrokeKind::Inside);
        }

        let is_held =
            response.is_pointer_button_down_on() && ui.input(|input| input.pointer.primary_down());
        let point = response.interact_pointer_pos().filter(|_| is_held)?;
        Some(minimap.to_world(rect, point))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_game::{files, map_text, write};
    use game_files::test_util::text_file;
    use gfx::terrain::cell_screen_center;
    use ini::Ini;
    use tmp::test_util::{TestTile, build_tmp};

    const LEFT: [u8; 3] = [10, 20, 30];
    const RIGHT: [u8; 3] = [40, 50, 60];
    const BLUE: [u8; 3] = [0, 0, 255];

    const ART: &str = "[HUT]\nFoundation=2x1\n[LAMP]\nFoundation=1x1\n";
    /// Rules, which a map may hold too.
    const RULES: &str = "[Colors]\nBlue=170,255,255\n[Alex]\nColor=Blue\n\
        [TREE05]\nRadarColor=0,192,0\n[ORE]\nRadarColor=220,200,0\n\
        [HUT]\nName=Hut\n[LAMP]\nInvisibleInGame=yes\n[TANK]\nName=Tank\n[SPY]\nRadarInvisible=yes\n";

    fn minimap(name: &str, terrain: &str, overlays: &[(i16, i16, u8, u8)], rest: &str) -> Minimap {
        let tile = TestTile {
            radar: [LEFT, RIGHT],
            ..TestTile::plain(3)
        };
        let game = vec![
            ("clear01.tem".to_string(), build_tmp([1, 1], &[Some(tile)])),
            text_file("artmd.ini", ART),
        ];
        let folder = write(&format!("minimap-{name}"), game);
        let files = files(&folder);
        // Cell (4, 3) has a tile without a picture.
        let text = map_text("TEMPERATE", terrain, overlays, &[(4, 3, 900, 0)]) + RULES + rest;
        let map = MapFile::parse(text.as_bytes()).unwrap();
        let types = Types::load(&files, &Ini::parse(text.as_bytes())).unwrap();
        Minimap::new(&map, &Theater::load(&files).unwrap(), &types)
    }

    /// The left and right colour of a cell, looked up where the minimap shows its centre.
    fn colours(minimap: &Minimap, x: i32, y: i32) -> [[u8; 3]; 2] {
        let size = egui::vec2(minimap.size[0] as f32, minimap.size[1] as f32);
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
        let centre = cell_screen_center(x, y, 0).map(|v| v as f32);
        let at = minimap.to_screen(rect, centre);
        [-0.5, 0.5].map(|half| {
            let at = at.y as usize * minimap.size[0] + (at.x + half) as usize;
            minimap.rgba[at * 4..at * 4 + 3].try_into().unwrap()
        })
    }

    #[test]
    fn a_cell_has_the_radar_colours_of_its_tile() {
        let minimap = minimap("tiles", "", &[], "");
        // Raised cells lie where they would at level 0.
        assert_eq!(colours(&minimap, 3, 4), [LEFT, RIGHT]);
        assert_eq!(colours(&minimap, 4, 4), [LEFT, RIGHT]);
        let [left, right] = colours(&minimap, 4, 3);
        assert_eq!(left, right, "a tile without a picture");
        assert!(left != LEFT && left != [0; 3]);
    }

    #[test]
    fn the_whole_map_has_no_holes() {
        let minimap = minimap("holes", "", &[], "");
        assert_eq!(minimap.size[0] * minimap.size[1] * 4, minimap.rgba.len());
        assert!(minimap.rgba.chunks(4).all(|pixel| pixel[..3] != [0; 3]));
    }

    #[test]
    fn what_stands_on_a_cell_covers_its_tile() {
        let ore = [(3, 4, 0, 0), (4, 4, 0, 0)];
        let units = "[Structures]\n0=Alex,HUT,256,4,4,0\n1=Alex,LAMP,256,2,4,0\n\
                     [Units]\n0=Nobody,TANK,256,4,2,0,Guard\n1=Alex,SPY,256,3,3,0,Guard\n";
        let minimap = minimap("things", "4003=TREE05\n5003=TREE05", &ore, units);
        assert_eq!(colours(&minimap, 3, 5), [[0, 192, 0]; 2]);
        assert_eq!(
            colours(&minimap, 3, 4),
            [[220, 200, 0]; 2],
            "ore over a tree"
        );
        assert_eq!(colours(&minimap, 4, 4), [BLUE; 2], "a building over ore");
        assert_eq!(colours(&minimap, 5, 4), [BLUE; 2], "all its foundation");
        assert_eq!(colours(&minimap, 2, 4), [LEFT, RIGHT], "a lamp");
        assert_eq!(colours(&minimap, 4, 2), [NO_COLOUR; 2]);
        assert_eq!(colours(&minimap, 3, 3), [LEFT, RIGHT], "off the radar");
    }

    #[test]
    fn points_go_to_the_screen_and_back() {
        let minimap = minimap("points", "", &[], "");
        let rect = egui::Rect::from_min_size(egui::pos2(8.0, 500.0), egui::vec2(200.0, 90.0));
        for world in [[0.0, 90.0], [-60.0, 120.0]] {
            let back = minimap.to_world(rect, minimap.to_screen(rect, world));
            assert!((back[0] - world[0]).abs() < 1e-2 && (back[1] - world[1]).abs() < 1e-2);
        }
    }

    #[test]
    fn the_minimap_fits_its_room_in_the_maps_proportions() {
        let minimap = minimap("fit", "", &[], "");
        let natural = minimap.fitted(egui::Vec2::INFINITY.min(egui::vec2(1e6, 1e6)));
        let ratio = natural.x / natural.y;
        for room in [egui::vec2(200.0, 1000.0), egui::vec2(1000.0, 50.0)] {
            let size = minimap.fitted(room);
            assert!((size.x / size.y - ratio).abs() < 1e-2);
            assert!(size.x <= room.x + 1e-2 && size.y <= room.y + 1e-2);
            assert!(size.x >= room.x - 1e-2 || size.y >= room.y - 1e-2);
        }
    }
}
