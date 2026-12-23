//! Vehicles and aircraft on the ground as sprites, placed as WorldAlteringEditor (CnCNet,
//! GPL-3.0, `UnitRenderer` by the WorldAlteringEditor authors) places them: the model's origin
//! on the centre of its cell at the cell's level, the turret moved forward by the type's offset,
//! all leaning on the ramp under them.

use game_files::{Look, Model, Theater};
use gfx::sprites::Sprite;
use gfx::terrain::{CELL_HEIGHT, CELL_WIDTH, cell_screen_center};
use mapfile::{IsoCell, Unit};

use crate::artist::{Artist, unit_sprite};
use crate::buildings::turret_models;
use crate::infantry::{Stand, standing};

/// Rows a turret and barrel count as nearer than the body, so they win where they touch it.
const TURRET_BIAS: i32 = 1;
const LEPTONS_PER_CELL: f32 = 256.0;
/// Map facings to a full turn.
const FACINGS_PER_TURN: f32 = 256.0;

/// The sprites of a vehicle or aircraft on `cell`; an aircraft never leans.
pub fn sprites(
    artist: &mut Artist,
    unit: &Unit,
    look: &Look,
    cell: &IsoCell,
    is_aircraft: bool,
) -> Vec<Sprite> {
    match look {
        Look::Model(model) => {
            let ramp = if model.tilts && !is_aircraft {
                ramp_under(artist.theater, cell)
            } else {
                0
            };
            model_sprites(artist, unit, model, cell, ramp)
        }
        Look::Picture(picture) => {
            let stand = Stand {
                id: &unit.id,
                owner: &unit.owner,
                facing: unit.facing,
                shift: [0, 0],
                has_own_shadow: false,
            };
            standing(artist, &stand, picture, cell)
        }
    }
}

fn model_sprites(
    artist: &mut Artist,
    unit: &Unit,
    model: &Model,
    cell: &IsoCell,
    ramp: u8,
) -> Vec<Sprite> {
    let remap = Some(artist.colour(&unit.owner));
    let (x, y) = (cell.x.into(), cell.y.into());
    let centre = cell_screen_center(x, y, cell.level.into());
    let ground_row = cell_screen_center(x, y, 0)[1];
    let mut parts = vec![(model.body.as_str(), [0, 0], 0)];
    if let Some(turret) = &model.turret {
        let shift = turret_shift(unit.facing, turret.offset[0]);
        let models = turret_models(artist, turret).into_iter();
        parts.extend(models.map(|name| (name, shift, TURRET_BIAS)));
    }
    parts
        .into_iter()
        .filter_map(|(name, shift, bias)| {
            let baked = artist.model(&unit.id, name, unit.facing, ramp)?;
            let top_left =
                std::array::from_fn(|axis| centre[axis] + shift[axis] - baked.origin[axis]);
            Some(Sprite {
                remap,
                lit: true,
                ..unit_sprite(baked.frame, top_left, [ground_row + shift[1] + bias; 2])
            })
        })
        .collect()
}

/// The kind of ramp a cell is; 0 for level ground.
fn ramp_under(theater: &Theater, cell: &IsoCell) -> u8 {
    theater
        .variant_for(cell.tile, cell.x, cell.y)
        .and_then(|variant| theater.variants(cell.tile).get(variant))
        .and_then(|template| template.blocks.get(usize::from(cell.subtile))?.as_ref())
        .map_or(0, |tile| tile.ramp_type)
}

/// The screen offset of a point `leptons` forward of a vehicle at a map facing: facing 0 is
/// north, up and to the right on the screen, turning clockwise.
fn turret_shift(facing: u8, leptons: i32) -> [i32; 2] {
    let angle = f32::from(facing) / FACINGS_PER_TURN * std::f32::consts::TAU;
    let cells = leptons as f32 / LEPTONS_PER_CELL;
    let (x, y) = (angle.sin() * cells, -angle.cos() * cells);
    [
        ((x - y) * (CELL_WIDTH / 2) as f32).round() as i32,
        ((x + y) * (CELL_HEIGHT / 2) as f32).round() as i32,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turret_moves_forward() {
        assert_eq!(turret_shift(0, 256), [30, -15]);
        assert_eq!(turret_shift(64, 256), [30, 15]);
        assert_eq!(turret_shift(128, 256), [-30, 15]);
        assert_eq!(turret_shift(192, 128), [-15, -8]);
        assert_eq!(turret_shift(37, 0), [0, 0]);
    }
}
