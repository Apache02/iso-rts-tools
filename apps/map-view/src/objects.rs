//! The map's terrain objects (trees, signs) and overlays (ore, walls, bridges) as sprites, their
//! pictures placed with the SHP canvas centred on their cell and moved as their type asks.

use std::collections::{BTreeMap, BTreeSet};

use game_files::{Files, Placing, Types};
use gfx::sprites::{FrameId, PaletteId, Sprite, SpriteFrame};
use gfx::terrain::{LEVEL_HEIGHT, cell_screen_center};
use mapfile::MapFile;
use shp::Shp;

/// Top-left world pixel of a frame stored at `frame_at` inside a SHP canvas of size `canvas`,
/// when the canvas is centred on `centre`.
pub fn frame_top_left(centre: [i32; 2], canvas: [u16; 2], frame_at: [u16; 2]) -> [i32; 2] {
    [0, 1].map(|axis| centre[axis] - i32::from(canvas[axis]) / 2 + i32::from(frame_at[axis]))
}

/// A frame added for drawing and where it sits in its canvas.
#[derive(Clone, Copy)]
pub struct Placed {
    pub frame: FrameId,
    pub at: [u16; 2],
}

/// Adds frame `index` of `shp` to `frames`; `None` for an empty frame.
pub fn add_frame(frames: &mut Vec<SpriteFrame>, shp: &Shp, index: usize) -> Option<Placed> {
    let frame = shp.frames.get(index)?;
    if frame.width == 0 || frame.height == 0 {
        return None;
    }
    frames.push(SpriteFrame {
        width: frame.width.into(),
        height: frame.height.into(),
        pixels: frame.pixels.clone(),
        lit: None,
    });
    Some(Placed {
        frame: (frames.len() - 1) as FrameId,
        at: [frame.x, frame.y],
    })
}

/// What one type draws.
struct Art {
    shp: Shp,
    placing: Placing,
    /// The frames added so far, by their index in the picture.
    added: BTreeMap<usize, Option<Placed>>,
}

impl Art {
    /// The sprites on cell `x`, `y` of the frame `data` names: its shadow, then its body.
    /// An error says that the picture has no such frame.
    fn sprites(
        &mut self,
        frames: &mut Vec<SpriteFrame>,
        map: &MapFile,
        (x, y): (i16, i16),
        data: usize,
    ) -> Result<Vec<Sprite>, String> {
        let Placing {
            palette,
            y_offset,
            height,
            shadow,
            frame_shift,
        } = self.placing;
        let count = self.shp.frames.len();
        // Shadows are the second half of the frames, so only even counts have them.
        let has_shadows = shadow && count >= 2 && count.is_multiple_of(2);
        let mut body = data;
        if frame_shift > 0 {
            let bodies = if has_shadows { count / 2 } else { count };
            body = (body + usize::from(frame_shift)) % bodies.max(1);
        }
        if body >= count {
            return Err(format!("no frame {body} of {count}"));
        }
        let Some(cell) = map.cell(x, y) else {
            return Ok(Vec::new());
        };
        let [cell_x, cell_y, level] = [cell.x.into(), cell.y.into(), cell.level.into()];
        let centre = cell_screen_center(cell_x, cell_y, level);
        let anchor = [centre[0], centre[1] + y_offset];
        // Depth counts from the cell's centre at level 0, as terrain counts it, so that raised
        // ground in front still covers what stands on the cell.
        let ground_row =
            cell_screen_center(cell_x, cell_y, 0)[1] + i32::from(height) * LEVEL_HEIGHT;
        let shadow = has_shadows.then_some(count / 2 + body);
        let mut sprites = Vec::new();
        for (index, is_shadow) in [(shadow, true), (Some(body), false)] {
            let Some(index) = index else { continue };
            let placed = *self
                .added
                .entry(index)
                .or_insert_with(|| add_frame(frames, &self.shp, index));
            if let Some(placed) = placed {
                sprites.push(Sprite {
                    frame: placed.frame,
                    top_left: frame_top_left(anchor, [self.shp.width, self.shp.height], placed.at),
                    ground_rows: [ground_row; 2],
                    shadow: is_shadow,
                    palette: palette as PaletteId,
                    remap: None,
                    floor: None,
                    lit: false,
                });
            }
        }
        Ok(sprites)
    }
}

/// The types of one kind met so far by upper-case name, `None` for one without a picture.
#[derive(Default)]
struct Gallery(BTreeMap<String, Option<Art>>);

impl Gallery {
    /// What the type `name` draws, read on its first use. A picture that is missing or cannot be
    /// read is one of the `problems`.
    fn art(
        &mut self,
        name: &str,
        problems: &mut BTreeSet<String>,
        read: impl FnOnce() -> (Result<Option<Shp>, String>, Placing),
    ) -> Option<&mut Art> {
        self.0
            .entry(name.to_uppercase())
            .or_insert_with_key(|name| {
                let (shp, placing) = read();
                match shp {
                    Ok(Some(shp)) => Some(Art {
                        shp,
                        placing,
                        added: BTreeMap::new(),
                    }),
                    Ok(None) => {
                        problems.insert(format!("{name}: no picture"));
                        None
                    }
                    Err(e) => {
                        problems.insert(format!("{name}: {e}"));
                        None
                    }
                }
            })
            .as_mut()
    }
}

/// The sprites of a map's terrain objects and overlays and the frames they use. Their palettes
/// are numbered by [`game_files::PaletteKind`].
pub struct ObjectSprites {
    pub frames: Vec<SpriteFrame>,
    pub objects: Vec<Sprite>,
    pub overlays: Vec<Sprite>,
    /// One line per thing that is not drawn, sorted, each once.
    pub problems: Vec<String>,
}

impl ObjectSprites {
    pub fn new(map: &MapFile, files: &Files, types: &Types) -> ObjectSprites {
        let mut frames = Vec::new();
        let mut problems = BTreeSet::new();

        let mut objects = Vec::new();
        let mut gallery = Gallery::default();
        for object in &map.terrain_objects {
            let name = &object.name;
            let art = gallery.art(name, &mut problems, || {
                (
                    types.object_picture(files, name),
                    types.object_placing(name),
                )
            });
            let Some(art) = art else { continue };
            match art.sprites(&mut frames, map, (object.x, object.y), 0) {
                Ok(sprites) => objects.extend(sprites),
                Err(problem) => {
                    problems.insert(format!("{}: {problem}", name.to_uppercase()));
                }
            }
        }

        let mut overlays = Vec::new();
        let mut gallery = Gallery::default();
        for overlay in &map.overlays {
            let Some(name) = types.overlay_name(overlay.number) else {
                problems.insert(format!("overlay number {}: no such type", overlay.number));
                continue;
            };
            let art = gallery.art(name, &mut problems, || {
                (
                    types.overlay_picture(files, name),
                    types.overlay_placing(name),
                )
            });
            let Some(art) = art else { continue };
            let cell = (overlay.x, overlay.y);
            match art.sprites(&mut frames, map, cell, overlay.data.into()) {
                Ok(sprites) => overlays.extend(sprites),
                Err(problem) => {
                    problems.insert(format!("{}: {problem}", name.to_uppercase()));
                }
            }
        }
        ObjectSprites {
            frames,
            objects,
            overlays,
            problems: problems.into_iter().collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_game::{files, map_text, picture, write};
    use game_files::PaletteKind;
    use game_files::test_util::TestFile;
    use ini::Ini;

    /// The sprites of a map with these `[Terrain]` lines and overlays.
    fn sprites(
        name: &str,
        pictures: Vec<TestFile>,
        terrain: &str,
        overlays: &[(i16, i16, u8, u8)],
    ) -> ObjectSprites {
        let folder = write(&format!("objects-{name}"), pictures);
        let files = files(&folder);
        let text = map_text("TEMPERATE", terrain, overlays, &[]);
        let map = MapFile::parse(text.as_bytes()).unwrap();
        let types = Types::load(&files, &Ini::parse(text.as_bytes())).unwrap();
        ObjectSprites::new(&map, &files, &types)
    }

    /// The first index of each sprite's frame.
    fn pixels(all: &ObjectSprites, sprites: &[Sprite]) -> Vec<u8> {
        sprites
            .iter()
            .map(|sprite| all.frames[sprite.frame as usize].pixels[0])
            .collect()
    }

    #[test]
    fn frame_top_left_centres_the_canvas_on_the_cell() {
        assert_eq!(frame_top_left([0, 0], [115, 101], [32, 0]), [-25, -50]);
        assert_eq!(frame_top_left([30, 15], [4, 2], [1, 1]), [29, 15]);
    }

    #[test]
    fn an_object_on_a_raised_cell_stands_at_its_level() {
        let all = sprites(
            "raised",
            vec![picture("tree05.tem", &[7])],
            "4003=TREE05",
            &[],
        );
        assert_eq!(all.objects.len(), 1);
        let sprite = all.objects[0];
        let centre = cell_screen_center(3, 4, 2);
        assert_eq!(sprite.top_left, frame_top_left(centre, [6, 4], [1, 2]));
        // Depth counts the row the cell would have at level 0, as terrain does.
        assert_eq!(sprite.ground_rows, [cell_screen_center(3, 4, 0)[1]; 2]);
        assert_eq!(sprite.palette, PaletteKind::Tiles as PaletteId);
        assert!(!sprite.shadow);
        assert_eq!(pixels(&all, &all.objects), [7]);
        assert!(all.problems.is_empty(), "{:?}", all.problems);
    }

    #[test]
    fn the_shadow_comes_from_the_second_half_and_is_drawn_first() {
        let all = sprites(
            "shadow",
            vec![picture("tree05.tem", &[7, 8])],
            "4003=TREE05",
            &[],
        );
        assert_eq!(pixels(&all, &all.objects), [8, 7]);
        assert_eq!(
            [all.objects[0].shadow, all.objects[1].shadow],
            [true, false]
        );
    }

    #[test]
    fn an_odd_count_of_frames_has_no_shadow() {
        let all = sprites(
            "odd",
            vec![picture("tree05.tem", &[7, 8, 9])],
            "4003=TREE05",
            &[],
        );
        assert_eq!(pixels(&all, &all.objects), [7]);
    }

    #[test]
    fn an_ore_tree_is_moved_and_uses_the_units_palette() {
        let all = sprites(
            "ore-tree",
            vec![picture("tibtre01.tem", &[7])],
            "4003=TIBTRE01",
            &[],
        );
        let sprite = all.objects[0];
        let [x, y] = cell_screen_center(3, 4, 2);
        assert_eq!(sprite.top_left, frame_top_left([x, y - 9], [6, 4], [1, 2]));
        assert_eq!(sprite.palette, PaletteKind::Units as PaletteId);
    }

    #[test]
    fn objects_of_one_name_share_their_frames() {
        let all = sprites(
            "shared",
            vec![picture("tree05.tem", &[7])],
            "4003=TREE05\n3004=tree05",
            &[],
        );
        assert_eq!(all.objects.len(), 2);
        assert_eq!(all.frames.len(), 1);
    }

    #[test]
    fn a_missing_or_broken_picture_is_one_problem() {
        let broken = vec![("tree06.tem".to_string(), vec![1, 2, 3])];
        let terrain = "4003=TREE99\n3004=TREE99\n5003=TREE06\n3005=TREE06";
        let all = sprites("missing", broken, terrain, &[(3, 4, 0, 0), (4, 3, 0, 0)]);
        assert!(all.objects.is_empty() && all.overlays.is_empty());
        assert_eq!(all.problems.len(), 3, "{:?}", all.problems);
        for start in [
            "ORE: no picture",
            "TREE06: tree06.tem: ",
            "TREE99: no picture",
        ] {
            assert!(
                all.problems.iter().any(|line| line.starts_with(start)),
                "{start} is not in {:?}",
                all.problems
            );
        }
    }

    #[test]
    fn an_overlay_draws_the_frame_its_data_names() {
        let ore = vec![picture("ore.shp", &[7, 8, 9, 10])];
        let all = sprites("overlay", ore, "", &[(4, 3, 0, 1)]);
        // The shadow of frame 1 of 4 is frame 3.
        assert_eq!(pixels(&all, &all.overlays), [10, 8]);
        let [x, y] = cell_screen_center(4, 3, 0);
        for sprite in &all.overlays {
            assert_eq!(sprite.palette, PaletteKind::Objects as PaletteId);
            assert_eq!(sprite.top_left, frame_top_left([x, y - 12], [6, 4], [1, 2]));
        }
    }

    #[test]
    fn a_shifted_overlay_turns_round_its_body_frames() {
        // BRIDGEB2 draws no shadows, so all four frames are bodies.
        let bridge = || vec![picture("bridgeb2.shp", &[7, 8, 9, 10])];
        let first = sprites("shift-0", bridge(), "", &[(4, 3, 2, 0)]);
        assert_eq!(pixels(&first, &first.overlays), [8]);
        let last = sprites("shift-3", bridge(), "", &[(4, 3, 2, 3)]);
        assert_eq!(pixels(&last, &last.overlays), [7]);
    }

    #[test]
    fn a_bridge_is_moved_up_and_counts_as_nearer() {
        let bridge = vec![picture("bridge2.shp", &[7, 8])];
        let all = sprites("bridge", bridge, "", &[(3, 4, 1, 0)]);
        assert_eq!(all.overlays.len(), 1);
        let sprite = all.overlays[0];
        let [x, y] = cell_screen_center(3, 4, 2);
        assert_eq!(sprite.top_left, frame_top_left([x, y - 31], [6, 4], [1, 2]));
        assert_eq!(
            sprite.ground_rows,
            [cell_screen_center(3, 4, 0)[1] + 4 * LEVEL_HEIGHT; 2]
        );
    }

    #[test]
    fn an_unknown_number_and_a_frame_past_the_end_are_problems() {
        let ore = vec![picture("ore.shp", &[7, 8, 9, 10])];
        let overlays = [(3, 4, 5, 0), (4, 3, 5, 0), (3, 5, 0, 9), (5, 3, 0, 9)];
        let all = sprites("past", ore, "", &overlays);
        assert!(all.overlays.is_empty());
        assert_eq!(
            all.problems,
            ["ORE: no frame 9 of 4", "overlay number 5: no such type"]
        );
    }
}
