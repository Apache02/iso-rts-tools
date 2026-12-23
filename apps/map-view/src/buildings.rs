//! Buildings as sprites, drawn the way WorldAlteringEditor (CnCNet, GPL-3.0, `BuildingRenderer`
//! by the WorldAlteringEditor authors) draws them: the picture centred on the top corner of the
//! top cell, at that cell's level; bib, shadow, body, turret, layers; the body cut at the front
//! corner of the foundation, so that the depth of each half follows the edge under it.

use std::collections::BTreeSet;

use game_files::{Building, Turret};
use gfx::sprites::{FrameId, PaletteId, Sprite};
use gfx::terrain::{CELL_HEIGHT, LEVEL_HEIGHT, cell_screen_center};
use mapfile::{FULL_HEALTH, IsoCell, Structure};

use crate::artist::{Artist, Sheet, plain_name, unit_sprite};
use crate::objects::frame_top_left;

/// Health below which a building shows its damaged pictures.
const DAMAGED_BELOW: u16 = FULL_HEALTH / 2;
/// The sides a wall joins others on, as cell offsets, in the order of the bits that number its
/// frames: up-right, down-right, down-left and up-left on the screen.
const WALL_SIDES: [[i16; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];
/// The frames of a wall in one state of damage: one for each set of joined sides.
const WALL_JOINS: usize = 1 << WALL_SIDES.len();

/// The cells with a wall, each with the upper-case name of its type.
pub type Walls = BTreeSet<(String, i16, i16)>;

/// Where a building stands on the screen.
#[derive(Clone, Copy)]
struct Footing {
    /// Where its pictures are centred: the top corner of its top cell, at that cell's level.
    anchor: [i32; 2],
    /// The ground row, at level 0, of its top cell's centre.
    top_row: i32,
    /// The centre of its front cell at level 0; the lower edges of the foundation run through it.
    south: [i32; 2],
    /// How far its top cell's level raises the ground, in pixels.
    lift: i32,
}

impl Footing {
    fn new(cell: &IsoCell, foundation: [u8; 2]) -> Footing {
        let (x, y, level) = (cell.x.into(), cell.y.into(), cell.level.into());
        let [width, height] = foundation.map(|side| i32::from(side.max(1)));
        let [top_x, top_y] = cell_screen_center(x, y, level);
        Footing {
            anchor: [top_x, top_y - CELL_HEIGHT / 2],
            top_row: cell_screen_center(x, y, 0)[1],
            south: cell_screen_center(x + width - 1, y + height - 1, 0),
            lift: level * LEVEL_HEIGHT,
        }
    }

    /// The ground row under a screen column along the lower edges: half a row up for each pixel
    /// away from the front corner.
    fn edge_row(&self, column: i32) -> i32 {
        self.south[1] - (column - self.south[0]).abs() / 2
    }
}

/// A part of a picture: its frame, top-left corner and ground rows.
type Part = (FrameId, [i32; 2], [i32; 2]);

/// The sprites of a building whose top cell is `cell`.
pub fn sprites(
    artist: &mut Artist,
    structure: &Structure,
    building: &Building,
    cell: &IsoCell,
    walls: &Walls,
) -> Vec<Sprite> {
    let id = &structure.id;
    let footing = Footing::new(cell, building.foundation);
    let remap = building.remapable.then(|| artist.colour(&structure.owner));
    let sprite = |(frame, top_left, ground_rows): Part| Sprite {
        palette: building.palette as PaletteId,
        remap,
        // What hangs past the foundation lies on the ground in front, at the top cell's level.
        floor: Some(footing.lift),
        ..unit_sprite(frame, top_left, ground_rows)
    };
    let shadow = |artist: &mut Artist, sheet: &Sheet, frame: usize, anchor, has: bool| {
        let placed = artist.frame(sheet, sheet.shadow_of(frame, has)?)?;
        let top_left = frame_top_left(anchor, sheet.canvas(), placed.at);
        Some(Sprite {
            shadow: true,
            ..sprite((placed.frame, top_left, [footing.south[1]; 2]))
        })
    };
    let mut sprites = Vec::new();

    if let Some(bib) = &building.bib
        && let Some(sheet) = artist.sheet(id, bib)
    {
        let parts = on_foundation(artist, &sheet, 0, footing.anchor, &footing, 0);
        sprites.extend(parts.map(sprite));
    }

    let is_damaged = structure.health < DAMAGED_BELOW;
    if let Some(sheet) = artist.sheet(id, &building.body) {
        let bodies = sheet.bodies(true);
        let frame = if building.wall {
            wall_frame(structure, walls, bodies)
        } else {
            usize::from(is_damaged && bodies > 1)
        };
        sprites.extend(shadow(artist, &sheet, frame, footing.anchor, true));
        let parts = on_foundation(artist, &sheet, frame, footing.anchor, &footing, 0);
        sprites.extend(parts.map(sprite));
    }

    if let Some(turret) = &building.turret {
        sprites.extend(turret_sprites(artist, structure, turret, &footing, remap));
    }

    for layer in &building.layers {
        let still = match &layer.damaged {
            Some(damaged) if is_damaged => damaged,
            _ => &layer.whole,
        };
        let Some(sheet) = artist.sheet(id, &still.picture) else {
            continue;
        };
        if still.frame >= sheet.bodies(still.shadow) {
            let name = plain_name(&still.picture);
            artist.note(id, &format!("no frame {} in {name}", still.frame));
            continue;
        }
        let anchor = [0, 1].map(|axis| footing.anchor[axis] + layer.offset[axis]);
        sprites.extend(shadow(artist, &sheet, still.frame, anchor, still.shadow));
        if layer.above {
            let parts = on_foundation(artist, &sheet, still.frame, anchor, &footing, 1);
            sprites.extend(parts.map(sprite));
        } else if let Some(placed) = artist.frame(&sheet, still.frame) {
            let top_left = frame_top_left(anchor, sheet.canvas(), placed.at);
            sprites.push(sprite((placed.frame, top_left, [footing.top_row; 2])));
        }
    }
    sprites
}

/// Frame `index` of a picture centred on `anchor`, cut at the front corner of the foundation,
/// each part `nearer` rows nearer than the edge under it.
fn on_foundation(
    artist: &mut Artist,
    sheet: &Sheet,
    index: usize,
    anchor: [i32; 2],
    footing: &Footing,
    nearer: i32,
) -> impl Iterator<Item = Part> + use<> {
    let frame = sheet.shp.frames.get(index);
    let (at, width) = frame.map_or(([0, 0], 0), |f| ([f.x, f.y], i32::from(f.width)));
    let [left, top] = frame_top_left(anchor, sheet.canvas(), at);
    let cut = (footing.south[0] - left).clamp(0, width);
    let halves = artist.halves(sheet, index, cut as usize);
    let footing = *footing;
    halves
        .into_iter()
        .zip([(left, left + cut), (left + cut, left + width)])
        .filter_map(move |(half, (from, to))| {
            let rows = [from, to].map(|column| footing.edge_row(column) + nearer);
            Some((half?, [from, top], rows))
        })
}

/// The model that turns on a building: its origin on the anchor moved by its offset, at the
/// building's facing, its furthest pixel one row nearer than the front corner.
fn turret_sprites(
    artist: &mut Artist,
    structure: &Structure,
    turret: &Turret,
    footing: &Footing,
    remap: Option<[u8; 3]>,
) -> Vec<Sprite> {
    let baked: Vec<_> = turret_models(artist, turret)
        .into_iter()
        .filter_map(|name| artist.model(&structure.id, name, structure.facing, 0))
        .collect();
    // One base for turret and barrel, so that their pixels keep their depth order.
    let furthest = baked.iter().map(|part| part.furthest_row).min();
    let row = footing.south[1] + 1 - furthest.unwrap_or(0);
    baked
        .into_iter()
        .map(|part| {
            let top_left = std::array::from_fn(|axis| {
                footing.anchor[axis] + turret.offset[axis] - part.origin[axis]
            });
            Sprite {
                remap,
                lit: true,
                ..unit_sprite(part.frame, top_left, [row; 2])
            }
        })
        .collect()
}

/// The models of a turret, itself and its barrel. The game has not both for every type, and
/// draws those it has.
pub fn turret_models<'t>(artist: &Artist, turret: &'t Turret) -> Vec<&'t str> {
    [turret.model.as_str(), turret.barrel.as_str()]
        .into_iter()
        .filter(|name| artist.has_model(name))
        .collect()
}

/// The body frame of a wall in a picture with `bodies` of them. Its states of damage share the
/// health evenly, the whole one first.
fn wall_frame(wall: &Structure, walls: &Walls, bodies: usize) -> usize {
    let id = wall.id.to_uppercase();
    let joins: usize = WALL_SIDES
        .iter()
        .enumerate()
        .filter(|(_, [x, y])| walls.contains(&(id.clone(), wall.x + x, wall.y + y)))
        .map(|(bit, _)| 1 << bit)
        .sum();
    let states = (bodies / WALL_JOINS).max(1);
    let lost = usize::from(FULL_HEALTH.saturating_sub(wall.health));
    let state = lost * states / (usize::from(FULL_HEALTH) + 1);
    (state * WALL_JOINS + joins).min(bodies.saturating_sub(1))
}
