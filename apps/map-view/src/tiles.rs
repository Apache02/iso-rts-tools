//! The tile pictures of a theater, ready for the terrain renderer, and the look of each cell.

use std::collections::BTreeMap;

use game_files::Theater;
use gfx::terrain::{CellLook, PictureId, TilePicture};
use mapfile::IsoCell;

/// Every tile picture of a theater, with the look of each tile number, variant and block.
pub struct TileLibrary {
    pub pictures: Vec<TilePicture>,
    looks: BTreeMap<(u16, usize, usize), CellLook>,
}

impl TileLibrary {
    pub fn new(theater: &Theater) -> TileLibrary {
        let mut pictures = Vec::new();
        let mut looks = BTreeMap::new();
        let mut add = |picture: TilePicture| {
            pictures.push(picture);
            (pictures.len() - 1) as PictureId
        };
        for number in 0..theater.tile_count() {
            let Ok(number) = u16::try_from(number) else {
                break;
            };
            for (variant, template) in theater.variants(number).iter().enumerate() {
                for (block, tile) in template.blocks.iter().enumerate() {
                    let Some(tile) = tile else {
                        continue;
                    };
                    let diamond = add(TilePicture {
                        width: tmp::CELL_WIDTH,
                        height: tmp::CELL_HEIGHT,
                        pixels: tile.diamond.clone(),
                        z: tile.diamond_z.clone(),
                    });
                    let extra = tile.extra.as_ref().map(|extra| {
                        let id = add(TilePicture {
                            width: extra.width,
                            height: extra.height,
                            pixels: extra.pixels.clone(),
                            z: extra.z.clone(),
                        });
                        let offset = [
                            extra.x.saturating_sub(tile.x),
                            extra.y.saturating_sub(tile.y),
                        ];
                        (id, offset)
                    });
                    looks.insert((number, variant, block), CellLook::Tile { diamond, extra });
                }
            }
        }
        TileLibrary { pictures, looks }
    }

    /// The look of a map cell, or `None` when its tile picture is missing.
    pub fn look(&self, theater: &Theater, cell: &IsoCell) -> Option<CellLook> {
        let variant = theater.variant_for(cell.tile, cell.x, cell.y)?;
        self.looks
            .get(&(cell.tile, variant, usize::from(cell.subtile)))
            .copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_files::test_util::{Folder, temperate, tiles_ini, write_yuri};
    use tmp::test_util::{TestExtra, TestTile, build_tmp};

    fn cell(tile: u16, subtile: u8) -> IsoCell {
        IsoCell {
            x: 3,
            y: 4,
            tile,
            subtile,
            level: 0,
        }
    }

    fn cliff() -> TestTile {
        TestTile {
            x: -30,
            y: 15,
            z: Some(12),
            extra: Some(TestExtra {
                x: 0,
                y: -15,
                width: 30,
                height: 44,
                fill: 6,
                z: Some(20),
            }),
            ..TestTile::plain(4)
        }
    }

    fn library(name: &str) -> (Theater, TileLibrary) {
        let folder = Folder::new(&format!("map-view-tiles-{name}"));
        let mut files = temperate(
            &tiles_ini(&[("Clear", "1"), ("Cliff", "1"), ("Gone", "1")]),
            "",
            "",
        );
        for (file, tile) in [
            ("clear01.tem", TestTile::plain(3)),
            ("cliff01.tem", cliff()),
        ] {
            files.push((file.to_string(), build_tmp([1, 1], &[Some(tile)])));
        }
        write_yuri(folder.path(), files);
        let theater = Theater::load(&crate::test_game::files(&folder)).unwrap();
        let library = TileLibrary::new(&theater);
        (theater, library)
    }

    #[test]
    fn look_of_a_plain_tile_is_its_diamond() {
        let (theater, library) = library("plain");
        let Some(CellLook::Tile { diamond, extra }) = library.look(&theater, &cell(0, 0)) else {
            panic!("no look");
        };
        assert_eq!(extra, None);
        let picture = &library.pictures[diamond as usize];
        assert_eq!((picture.width, picture.height), (60, 30));
        assert_eq!(picture.pixels[28], 3);
    }

    #[test]
    fn look_of_a_tile_with_extra_has_the_offset() {
        let (theater, library) = library("extra");
        let Some(CellLook::Tile { diamond, extra }) = library.look(&theater, &cell(1, 0)) else {
            panic!("no look");
        };
        // The first pixel of the diamond's top row.
        assert_eq!(library.pictures[diamond as usize].z[28], 12);
        let (id, offset) = extra.unwrap();
        assert_eq!(offset, [30, -30]);
        let picture = &library.pictures[id as usize];
        assert_eq!((picture.width, picture.height), (30, 44));
        assert_eq!((picture.pixels[0], picture.z[0]), (6, 20));
    }

    #[test]
    fn missing_tile_has_no_look() {
        let (theater, library) = library("missing");
        assert_eq!(library.look(&theater, &cell(2, 0)), None);
        assert_eq!(library.look(&theater, &cell(0, 1)), None);
        assert_eq!(library.look(&theater, &cell(9, 0)), None);
    }
}
