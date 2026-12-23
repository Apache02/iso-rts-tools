//! Voxel models baked into lit sprite frames, each model read and each facing on each ramp baked
//! once.

use std::collections::BTreeMap;

use gfx::sprites::{FrameId, LitPixels, SpriteFrame};
use voxel_bake::{GAME_PITCH, GAME_YAW, Normals, Prepared, View, bake_facing};

use crate::artist::Artist;

/// A baked frame and where the model's origin lies in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VoxelFrame {
    pub frame: FrameId,
    pub origin: [i32; 2],
    /// The row offset of the drawn pixel whose ground lies furthest back.
    pub furthest_row: i32,
}

/// A model ready to bake, with its section count.
struct Model {
    prepared: Prepared,
    sections: usize,
}

/// The models of one map by name, and what was baked of them.
#[derive(Default)]
pub struct Voxels {
    models: BTreeMap<String, Option<Model>>,
    /// Frames by model, bake facing and ramp.
    frames: BTreeMap<(String, u8, u8), Option<VoxelFrame>>,
}

impl Artist<'_> {
    /// Whether the game has the model `name`.
    pub fn has_model(&self, name: &str) -> bool {
        self.files.read(&format!("{name}.vxl")).is_some()
    }

    /// The model `name` of the type `id` at map facing `facing` (0 north, clockwise, 256 to a
    /// turn) leaning on `ramp`; `None` when it cannot be read or draws nothing.
    pub fn model(&mut self, id: &str, name: &str, facing: u8, ramp: u8) -> Option<VoxelFrame> {
        let facing = bake_facing(facing);
        let key = (name.to_string(), facing, ramp);
        if let Some(found) = self.voxels.frames.get(&key) {
            return *found;
        }
        if !self.voxels.models.contains_key(name) {
            let model = self.read_model(id, name);
            self.voxels.models.insert(name.to_string(), model);
        }
        let view = View {
            yaw: GAME_YAW,
            pitch: GAME_PITCH,
            facing,
            pixels_per_voxel: 1,
            ramp,
        };
        let baked = self.voxels.models[name]
            .as_ref()
            .and_then(|model| bake(self.frames, model, view));
        self.voxels.frames.insert(key, baked);
        baked
    }

    fn read_model(&mut self, id: &str, name: &str) -> Option<Model> {
        let file = format!("{name}.vxl");
        let Some(bytes) = self.files.read(&file) else {
            self.note(id, &format!("no model {file}"));
            return None;
        };
        let model = match vxl::parse(&bytes) {
            Ok(model) => model,
            Err(e) => {
                self.note(id, &format!("{file}: {e}"));
                return None;
            }
        };
        // Without its HVA a model is placed by its own sections, as voxel viewers do.
        let file = format!("{name}.hva");
        let hva = match self.files.read(&file).map(|bytes| hva::parse(&bytes)) {
            Some(Ok(hva)) => Some(hva),
            Some(Err(e)) => {
                self.note(id, &format!("{file}: {e}"));
                None
            }
            None => {
                self.note(id, &format!("no {file}"));
                None
            }
        };
        Some(Model {
            prepared: voxel_bake::prepare_with(&model, hva.as_ref(), Normals::File),
            sections: model.sections.len(),
        })
    }
}

fn bake(frames: &mut Vec<SpriteFrame>, model: &Model, view: View) -> Option<VoxelFrame> {
    let frame = voxel_bake::bake(&model.prepared, &vec![true; model.sections], view);
    if frame.width == 0 || frame.height == 0 {
        return None;
    }
    // Rounding to a narrower type stops at its ends.
    let rows: Vec<i16> = frame.ground.iter().map(|row| row.round() as i16).collect();
    let furthest_row = rows
        .iter()
        .zip(&frame.color)
        .filter(|(_, index)| **index != 0)
        .map(|(row, _)| i32::from(*row))
        .min()
        .unwrap_or(0);
    frames.push(SpriteFrame {
        width: frame.width,
        height: frame.height,
        pixels: frame.color,
        lit: Some(LitPixels {
            normals: frame.normal,
            rows,
        }),
    });
    Some(VoxelFrame {
        frame: (frames.len() - 1) as FrameId,
        origin: frame.origin,
        furthest_row,
    })
}
