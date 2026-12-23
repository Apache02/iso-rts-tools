//! Infantry as sprites, standing in their facing, placed as WorldAlteringEditor (CnCNet,
//! GPL-3.0, `InfantryRenderer` and `CellMath.GetSubCellOffset` by the WorldAlteringEditor
//! authors) places them: the picture centred on their corner of the cell, at its level.

use game_files::Standing;
use gfx::sprites::Sprite;
use gfx::terrain::cell_screen_center;
use mapfile::{Infantry, IsoCell};

use crate::artist::{Artist, plain_name, unit_sprite};
use crate::objects::frame_top_left;

/// Pixels from the centre of a cell to each of its sub cells.
const SUB_CELLS: [[i32; 2]; 5] = [[0, 0], [0, -7], [15, 0], [-15, 0], [0, 7]];

/// Something that stands on a cell in one of eight facings.
pub struct Stand<'a> {
    pub id: &'a str,
    pub owner: &'a str,
    pub facing: u8,
    /// Pixels from the centre of its cell.
    pub shift: [i32; 2],
    /// Whether its body frames hold a shadow of their own.
    pub has_own_shadow: bool,
}

/// The sprites of a soldier on `cell`.
pub fn sprites(
    artist: &mut Artist,
    soldier: &Infantry,
    picture: &Standing,
    cell: &IsoCell,
) -> Vec<Sprite> {
    let stand = Stand {
        id: &soldier.id,
        owner: &soldier.owner,
        facing: soldier.facing,
        shift: SUB_CELLS
            .get(usize::from(soldier.sub_cell))
            .copied()
            .unwrap_or_default(),
        has_own_shadow: true,
    };
    standing(artist, &stand, picture, cell)
}

/// The sprites of a picture that stands on `cell`: its shadows, then its body.
pub fn standing(
    artist: &mut Artist,
    stand: &Stand,
    standing: &Standing,
    cell: &IsoCell,
) -> Vec<Sprite> {
    let Some(sheet) = artist.sheet(stand.id, &standing.picture) else {
        return Vec::new();
    };
    let index = standing.frame(stand.facing);
    if index >= sheet.bodies(true) {
        let name = plain_name(&standing.picture);
        artist.note(stand.id, &format!("no frame {index} in {name}"));
        return Vec::new();
    }
    let remap = standing.remapable.then(|| artist.colour(stand.owner));
    let (x, y) = (cell.x.into(), cell.y.into());
    let at_level = |level| {
        let centre = cell_screen_center(x, y, level);
        [centre[0] + stand.shift[0], centre[1] + stand.shift[1]]
    };
    let shadow = sheet
        .shadow_of(index, true)
        .and_then(|shadow| artist.frame(&sheet, shadow));
    let [body, own_shadow] = if stand.has_own_shadow {
        artist.split(&sheet, index)
    } else {
        [artist.frame(&sheet, index), None]
    };
    [(shadow, true), (own_shadow, true), (body, false)]
        .into_iter()
        .filter_map(|(placed, is_shadow)| {
            let placed = placed?;
            let top_left = frame_top_left(at_level(cell.level.into()), sheet.canvas(), placed.at);
            Some(Sprite {
                shadow: is_shadow,
                remap: remap.filter(|_| !is_shadow),
                ..unit_sprite(placed.frame, top_left, [at_level(0)[1]; 2])
            })
        })
        .collect()
}
