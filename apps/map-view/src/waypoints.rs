//! Waypoints: numbered discs over the map, equally large however it is zoomed. The minimap has only
//! those where players start.

use gfx::terrain::cell_screen_center;
use mapfile::{MapFile, Waypoint};

/// Radii of the discs, in points.
const START: f32 = 10.0;
const OTHER: f32 = 8.5;
const ON_MINIMAP: f32 = 5.0;

const START_COLOUR: egui::Color32 = egui::Color32::WHITE;
const OTHER_COLOUR: egui::Color32 = egui::Color32::from_rgb(255, 214, 90);

/// The outline's width as a part of the radius.
const OUTLINE: f32 = 0.16;
/// The height of a number as a part of the radius: of one digit, and of more digits times their
/// count, so that they fit in the disc.
const DIGIT: f32 = 1.6;
const DIGITS: f32 = 3.3;

/// Marks a waypoint of the map with its centre `at`: a start with the player's number, another
/// with its own.
pub fn mark(painter: &egui::Painter, at: egui::Pos2, waypoint: &Waypoint) {
    match waypoint.player {
        Some(player) => disc(painter, at, START, START_COLOUR, player.into()),
        None => disc(painter, at, OTHER, OTHER_COLOUR, waypoint.number),
    }
}

/// Marks a player's start on the minimap.
pub fn mark_small(painter: &egui::Painter, at: egui::Pos2, player: u8) {
    disc(painter, at, ON_MINIMAP, START_COLOUR, player.into());
}

fn disc(painter: &egui::Painter, at: egui::Pos2, radius: f32, fill: egui::Color32, number: u16) {
    let number = number.to_string();
    let height = radius * DIGIT.min(DIGITS / number.len() as f32);
    let outline = egui::Stroke::new(radius * OUTLINE, egui::Color32::BLACK);
    painter.circle(at, radius, fill, outline);
    painter.text(
        at,
        egui::Align2::CENTER_CENTER,
        number,
        egui::FontId::proportional(height),
        egui::Color32::BLACK,
    );
}

/// What the panel calls a waypoint.
pub fn name(waypoint: &Waypoint) -> String {
    match waypoint.player {
        Some(player) => format!("Start of player {player}"),
        None => format!("Waypoint {}", waypoint.number),
    }
}

/// The world point in the middle of a waypoint's cell, at the level of the ground there.
pub fn on_ground(map: &MapFile, waypoint: &Waypoint) -> [f32; 2] {
    let level = map
        .cell(waypoint.x, waypoint.y)
        .map_or(0, |cell| cell.level);
    centre(waypoint, level)
}

/// The same at level 0, where the minimap shows it.
pub fn on_minimap(waypoint: &Waypoint) -> [f32; 2] {
    centre(waypoint, 0)
}

fn centre(waypoint: &Waypoint, level: u8) -> [f32; 2] {
    cell_screen_center(waypoint.x.into(), waypoint.y.into(), level.into()).map(|v| v as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_game::map_text;

    #[test]
    fn a_waypoint_stands_on_its_raised_cell() {
        let text = map_text("TEMPERATE", "", &[], &[]) + "[Waypoints]\n0=4003\n";
        let map = MapFile::parse(text.as_bytes()).unwrap();
        assert_eq!(on_minimap(&map.waypoints[0]), [-30.0, 105.0]);
        assert_eq!(on_ground(&map, &map.waypoints[0]), [-30.0, 105.0 - 30.0]);
    }
}
