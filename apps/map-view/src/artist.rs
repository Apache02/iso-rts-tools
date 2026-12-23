//! What the buildings, vehicles and infantry of one map are drawn with: each picture read and
//! each frame added once.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use game_files::{Files, PaletteKind, Picture, Theater, Types};
use gfx::sprites::{FrameId, PaletteId, Sprite, SpriteFrame};
use mapfile::MapFile;
use shp::Shp;

use crate::objects::{Placed, add_frame};
use crate::voxels::Voxels;

/// The colour of an owner that has none.
pub const NO_COLOUR: [u8; 3] = [128, 128, 128];
/// The palette index soldiers' own shadows are drawn with in their body frames.
const SHADOW_INDEX: u8 = 12;

/// A picture that was read.
#[derive(Clone)]
pub struct Sheet {
    /// Its place among the sheets, by which its frames are kept.
    id: usize,
    pub shp: Rc<Shp>,
}

impl Sheet {
    /// How many of its frames are bodies: half when the second half are shadows.
    pub fn bodies(&self, shadows: bool) -> usize {
        let count = self.shp.frames.len();
        if shadows && count >= 2 && count.is_multiple_of(2) {
            count / 2
        } else {
            count
        }
    }

    /// The shadow of body frame `frame`, if it has one.
    pub fn shadow_of(&self, frame: usize, shadows: bool) -> Option<usize> {
        let bodies = self.bodies(shadows);
        (bodies < self.shp.frames.len() && frame < bodies).then_some(bodies + frame)
    }

    pub fn canvas(&self) -> [u16; 2] {
        [self.shp.width, self.shp.height]
    }
}

pub struct Artist<'a> {
    pub map: &'a MapFile,
    pub files: &'a Files,
    pub theater: &'a Theater,
    pub types: &'a Types,
    pub frames: &'a mut Vec<SpriteFrame>,
    /// One line per thing that is not drawn as it should be.
    pub problems: BTreeSet<String>,
    pub voxels: Voxels,
    sheets: BTreeMap<Picture, Option<Sheet>>,
    /// Frames added so far by sheet and index.
    whole: BTreeMap<(usize, usize), Option<Placed>>,
    /// Frames cut in two, by sheet, index and the column they are cut at.
    halves: BTreeMap<(usize, usize, usize), [Option<FrameId>; 2]>,
    /// Frames with their own shadow taken out, and that shadow.
    split: BTreeMap<(usize, usize), [Option<Placed>; 2]>,
}

impl<'a> Artist<'a> {
    pub fn new(
        map: &'a MapFile,
        files: &'a Files,
        theater: &'a Theater,
        types: &'a Types,
        frames: &'a mut Vec<SpriteFrame>,
    ) -> Artist<'a> {
        Artist {
            map,
            files,
            theater,
            types,
            frames,
            problems: BTreeSet::new(),
            voxels: Voxels::default(),
            sheets: BTreeMap::new(),
            whole: BTreeMap::new(),
            halves: BTreeMap::new(),
            split: BTreeMap::new(),
        }
    }

    /// Notes what is wrong with the type `id`.
    pub fn note(&mut self, id: &str, problem: &str) {
        self.problems
            .insert(format!("{}: {problem}", id.to_uppercase()));
    }

    /// The colour of the owner of something.
    pub fn colour(&mut self, owner: &str) -> [u8; 3] {
        self.types.house_colour(owner).unwrap_or_else(|| {
            self.problems.insert(format!("house {owner}: no colour"));
            NO_COLOUR
        })
    }

    /// The picture, read on its first use for the type `id`. One that is missing or cannot be
    /// read is a problem.
    pub fn sheet(&mut self, id: &str, picture: &Picture) -> Option<Sheet> {
        if let Some(found) = self.sheets.get(picture) {
            return found.clone();
        }
        let sheet = match picture.read(self.files) {
            Ok(Some(shp)) => Some(Sheet {
                id: self.sheets.len(),
                shp: Rc::new(shp),
            }),
            Ok(None) => {
                self.note(id, &format!("no picture {}", plain_name(picture)));
                None
            }
            Err(e) => {
                self.note(id, &e);
                None
            }
        };
        self.sheets.insert(picture.clone(), sheet.clone());
        sheet
    }

    /// Frame `index` of a picture; `None` for an empty one.
    pub fn frame(&mut self, sheet: &Sheet, index: usize) -> Option<Placed> {
        *self
            .whole
            .entry((sheet.id, index))
            .or_insert_with(|| add_frame(self.frames, &sheet.shp, index))
    }

    /// Frame `index` of a picture cut before column `cut`; `None` for a part without columns.
    pub fn halves(&mut self, sheet: &Sheet, index: usize, cut: usize) -> [Option<FrameId>; 2] {
        let Some(frame) = sheet.shp.frames.get(index).filter(|f| f.height > 0) else {
            return [None, None];
        };
        *self
            .halves
            .entry((sheet.id, index, cut))
            .or_insert_with(|| {
                [(0, cut), (cut, frame.width.into())].map(|(from, to)| {
                    (from < to).then(|| {
                        self.frames.push(columns(frame, from, to));
                        (self.frames.len() - 1) as FrameId
                    })
                })
            })
    }

    /// Frame `index` of a soldier's picture without its own shadow, and that shadow; `None` for
    /// a part without pixels.
    pub fn split(&mut self, sheet: &Sheet, index: usize) -> [Option<Placed>; 2] {
        *self
            .split
            .entry((sheet.id, index))
            .or_insert_with(|| split_frame(self.frames, &sheet.shp, index))
    }
}

/// The name of a picture in any theater, the last it is looked for by.
pub fn plain_name(picture: &Picture) -> &str {
    picture.names().last().map_or("", String::as_str)
}

/// A sprite in the units palette, to be changed where a thing differs.
pub fn unit_sprite(frame: FrameId, top_left: [i32; 2], ground_rows: [i32; 2]) -> Sprite {
    Sprite {
        frame,
        top_left,
        ground_rows,
        shadow: false,
        palette: PaletteKind::Units as PaletteId,
        remap: None,
        floor: None,
        lit: false,
    }
}

/// Columns `from..to` of a frame, as a frame of their own.
fn columns(frame: &shp::Frame, from: usize, to: usize) -> SpriteFrame {
    let rows = frame.pixels.chunks_exact(usize::from(frame.width).max(1));
    SpriteFrame {
        width: (to - from) as u32,
        height: frame.height.into(),
        pixels: rows.flat_map(|row| &row[from..to]).copied().collect(),
        lit: None,
    }
}

fn split_frame(frames: &mut Vec<SpriteFrame>, shp: &Shp, index: usize) -> [Option<Placed>; 2] {
    let Some(frame) = shp.frames.get(index) else {
        return [None, None];
    };
    [false, true].map(|is_shadow| {
        let pixels: Vec<u8> = frame
            .pixels
            .iter()
            .map(|&pixel| {
                if (pixel == SHADOW_INDEX) == is_shadow {
                    pixel
                } else {
                    0
                }
            })
            .collect();
        if pixels.iter().all(|&pixel| pixel == 0) {
            return None;
        }
        frames.push(SpriteFrame {
            width: frame.width.into(),
            height: frame.height.into(),
            pixels,
            lit: None,
        });
        Some(Placed {
            frame: (frames.len() - 1) as FrameId,
            at: [frame.x, frame.y],
        })
    })
}
