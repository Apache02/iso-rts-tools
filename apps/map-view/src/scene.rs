//! The map on the graphics card, and how the window looks at it.

use std::sync::Arc;

use gfx::border::BorderRenderer;
use gfx::labels::{GlyphAtlas, LabelRenderer};
use gfx::shrink::Shrinker;
use gfx::sprites::{Lighting, SpriteRenderer};
use gfx::terrain::{CellLook, TerrainCell, TerrainRenderer, snap_pan};
use mapfile::IsoCell;

use crate::camera::{
    Bounds, Camera, cell_at, first_scale, playable_bounds, scroll_velocity, to_scene, to_window,
    view_size, zoom_pan, zoomed,
};
use crate::labels::cell_labels;
use crate::load::{Ground, LoadedMap};
use crate::waypoints;

const TILES_DO_NOT_FIT: &str = "The tiles do not fit in this graphics card's textures";
const OBJECTS_DO_NOT_FIT: &str = "The objects do not fit in this graphics card's textures";

/// How voxel models are lit, as tuned by eye in the engine this viewer comes from: the game's
/// files do not say. The direction has length 1.
const LIGHTING: Lighting = Lighting {
    direction: [-0.150, 0.853, 0.500],
    ambient: 1.0,
    diffuse: 0.6,
    specular: 0.5,
    shininess: 6.0,
};

/// What of the map is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shown {
    pub overlays: bool,
    pub objects: bool,
    pub buildings: bool,
    /// Vehicles and aircraft.
    pub vehicles: bool,
    pub infantry: bool,
    /// The waypoints, among them where the players start.
    pub waypoints: bool,
    /// The outlines of the cells.
    pub grid: bool,
    /// The numbers of the cells.
    pub numbers: bool,
}

impl Default for Shown {
    fn default() -> Self {
        Shown {
            overlays: true,
            objects: true,
            buildings: true,
            vehicles: true,
            infantry: true,
            waypoints: true,
            grid: false,
            numbers: false,
        }
    }
}

const NOTHING: Bounds = Bounds {
    min: [0.0, 0.0],
    max: [0.0, 0.0],
};

/// The parts of the map.
struct Area {
    /// Has a border drawn around it.
    playable: Bounds,
    /// Holds the centre of the view.
    whole: Bounds,
}

/// The open map, its place on the graphics card and the view of it.
pub struct Scene {
    terrain: TerrainRenderer,
    sprites: SpriteRenderer,
    /// The numbers of the cells.
    labels: LabelRenderer,
    glyphs: GlyphAtlas,
    /// How many times smaller the map is that `labels` are laid out for, if they are.
    labelled: Option<u32>,
    /// Draws the map smaller than the game does.
    shrinker: Shrinker,
    /// Around the playable area.
    border: BorderRenderer,
    /// The theater whose tiles are on the graphics card.
    uploaded: Option<Arc<Ground>>,
    map: Option<(LoadedMap, Area)>,
    /// What did not fit on the graphics card.
    pub notes: Vec<&'static str>,
    pub shown: Shown,
    camera: Camera,
    /// Window pixels per game pixel.
    scale: f32,
    window: [u32; 2],
    /// From the window's centre to that of the area the panel leaves free, in window pixels.
    shift: [f32; 2],
}

impl Scene {
    pub fn new(device: &wgpu::Device, color_format: wgpu::TextureFormat) -> Scene {
        Scene {
            terrain: TerrainRenderer::new(device, color_format),
            sprites: SpriteRenderer::new(device, color_format),
            labels: LabelRenderer::new(device, color_format),
            glyphs: GlyphAtlas::pixel_font(),
            labelled: None,
            shrinker: Shrinker::new(device, color_format),
            border: BorderRenderer::new(device, color_format),
            uploaded: None,
            map: None,
            notes: Vec::new(),
            shown: Shown::default(),
            camera: Camera { pan: [0.0, 0.0] },
            scale: 1.0,
            window: [1, 1],
            shift: [0.0, 0.0],
        }
    }

    pub fn map(&self) -> Option<&LoadedMap> {
        self.map.as_ref().map(|(map, _)| map)
    }

    /// Shows a map from the middle of its playable area.
    pub fn set_map(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, map: LoadedMap) {
        self.notes.clear();
        let ground = &map.ground;
        let is_uploaded = |uploaded: &Arc<Ground>| Arc::ptr_eq(uploaded, ground);
        if !self.uploaded.as_ref().is_some_and(is_uploaded) {
            let [tiles, _, _] = &ground.theater.palettes;
            let fits = self
                .terrain
                .set_tiles(device, queue, &ground.library.pictures, tiles)
                .is_ok();
            self.uploaded = fits.then(|| ground.clone());
        }
        if self.uploaded.is_some() {
            self.terrain.set_cells(device, &map.cells);
        } else {
            self.notes.push(TILES_DO_NOT_FIT);
            self.terrain.set_cells(device, &plain_cells(&map));
        }
        self.sprites.set_lighting(queue, LIGHTING);
        let frames = &map.sprites.frames;
        let objects_fit = self
            .sprites
            .set_frames(device, queue, frames, &ground.theater.palettes)
            .is_ok();
        if !objects_fit {
            self.notes.push(OBJECTS_DO_NOT_FIT);
        }

        let playable = playable_bounds(map.map.local_corners());
        let cells = map.map.cells.iter();
        let whole = Bounds::around_cells(cells.map(|cell| [cell.x.into(), cell.y.into()]));
        self.camera = Camera::centred_on(playable);
        self.scale = first_scale(self.window);
        self.labels.set_atlas(device, queue, &self.glyphs);
        self.labelled = None;
        self.map = Some((map, Area { playable, whole }));
        self.update_sprites(device);
    }

    /// Puts the sprites of the kinds shown on the graphics card.
    pub fn update_sprites(&mut self, device: &wgpu::Device) {
        let mut sprites = Vec::new();
        if let Some((map, _)) = &self.map
            && !self.notes.contains(&OBJECTS_DO_NOT_FIT)
        {
            for (is_shown, kind) in [
                (self.shown.objects, &map.sprites.objects),
                (self.shown.overlays, &map.sprites.overlays),
                (self.shown.buildings, &map.units.buildings),
                (self.shown.vehicles, &map.units.vehicles),
                (self.shown.infantry, &map.units.infantry),
            ] {
                if is_shown {
                    sprites.extend_from_slice(kind);
                }
            }
        }
        self.sprites.set_sprites(device, &sprites);
    }

    /// Takes the size of the window and the shift of the area the panel leaves free, and keeps
    /// the view inside the map.
    pub fn set_view(&mut self, window: [u32; 2], shift: [f32; 2]) {
        self.window = window;
        self.shift = shift;
        let Some((_, area)) = &self.map else {
            return;
        };
        // Only the centre of the view is held, so that raised ground at the edges shows.
        self.camera.clamp(area.whole);
    }

    /// The area the game is played in; nothing without a map.
    pub fn playable(&self) -> Bounds {
        self.map.as_ref().map_or(NOTHING, |(_, area)| area.playable)
    }

    /// The part of the world in the area the panel leaves free.
    pub fn seen(&self) -> Bounds {
        let half = free_area(self.window, self.shift).map(|v| v / 2.0 / self.scale);
        let centre = self.camera.pan.map(|v| -v);
        Bounds {
            min: [centre[0] - half[0], centre[1] - half[1]],
            max: [centre[0] + half[0], centre[1] + half[1]],
        }
    }

    /// Brings the view back inside the map.
    pub fn hold(&mut self) {
        self.set_view(self.window, self.shift);
    }

    /// Marks the waypoints on the map, if they are shown.
    pub fn draw_waypoints(&self, painter: &egui::Painter) {
        let Some((loaded, _)) = self.map.as_ref().filter(|_| self.shown.waypoints) else {
            return;
        };
        // The first ones, where players start, cover the others.
        for waypoint in loaded.map.waypoints.iter().rev() {
            let world = waypoints::on_ground(&loaded.map, waypoint);
            let at = to_window(self.window, self.scale, self.pan(), world);
            // The interface counts in points.
            let [x, y] = at.map(|v| v / painter.pixels_per_point());
            waypoints::mark(painter, egui::pos2(x, y), waypoint);
        }
    }

    /// Puts a world point in the middle of the view.
    pub fn look_at(&mut self, point: [f32; 2]) {
        self.camera.pan = point.map(|v| -v);
    }

    /// Moves the view by window pixels.
    pub fn pan_by(&mut self, delta: [f32; 2]) {
        self.camera.pan_by(delta.map(|v| v / self.scale));
    }

    /// Scrolls for `seconds` with the right button held at `anchor` and the pointer at `cursor`,
    /// both in window pixels. Whether the view is being moved.
    pub fn scroll(&mut self, anchor: [f32; 2], cursor: [f32; 2], seconds: f32) -> bool {
        // On a shrunk map the distance and the speed count in window pixels, so that the view
        // does not start at the least move, nor crawl.
        let unit = self.scale.max(1.0);
        let offset = std::array::from_fn(|axis| (cursor[axis] - anchor[axis]) / unit);
        let velocity = scroll_velocity(offset);
        // The view moves towards the cursor, so the map moves the other way.
        self.pan_by(velocity.map(|v| -v * unit * seconds));
        velocity != [0.0, 0.0]
    }

    /// Zooms in by whole steps, or out when below 0, around a window point.
    pub fn zoom(&mut self, steps: i32, cursor: [f32; 2]) {
        let old = self.scale;
        let new = zoomed(old, steps);
        let pan = zoom_pan(cursor, self.window, old, new, self.pan());
        self.scale = new;
        self.camera.pan = std::array::from_fn(|axis| pan[axis] - self.shift[axis] / new);
    }

    /// The cell drawn at a window point; `None` over the panel.
    pub fn cell_at(&self, cursor: [f32; 2]) -> Option<&IsoCell> {
        let (map, _) = self.map.as_ref()?;
        if !is_free(self.window, self.shift, cursor) {
            return None;
        }
        let screen = cursor.map(|v| v / self.scale);
        cell_at(&map.map, to_scene(self.view_size(), self.pan(), screen))
    }

    /// The pan of the whole window, whose centre the panel moves away from the camera's.
    fn pan(&self) -> [f32; 2] {
        std::array::from_fn(|axis| self.camera.pan[axis] + self.shift[axis] / self.scale)
    }

    /// The window's size in game pixels.
    fn view_size(&self) -> [u32; 2] {
        view_size(self.window, self.scale)
    }

    /// Records the map into the frame's colour and depth views.
    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        color: &wgpu::TextureView,
        depth: &wgpu::TextureView,
    ) {
        self.update_labels(device);
        let (view, pan) = (self.view_size(), self.pan());
        let (terrain, sprites, grid) = (&self.terrain, &self.sprites, self.shown.grid);
        let draw_map = |pass: &mut wgpu::RenderPass| {
            terrain.draw(queue, pass, view, pan, grid);
            sprites.draw(queue, pass, view, pan);
        };
        let times = shrunk(self.scale);
        if times > 1 {
            let (large, large_depth, _) = self.shrinker.target(device, self.window, times);
            draw_map(&mut begin_pass(encoder, large, large_depth));
            let mut pass = begin_pass(encoder, color, depth);
            self.shrinker.draw(&mut pass);
            if self.shown.numbers {
                // The numbers are laid out in window pixels, around the same origin.
                let pan = snap_pan(view, pan).map(|v| v * self.scale);
                self.labels.draw(queue, &mut pass, self.window, pan);
            }
            self.draw_border(queue, &mut pass);
        } else {
            self.shrinker.release();
            let mut pass = begin_pass(encoder, color, depth);
            // Drawing a view `scale` times smaller stretches every game pixel to `scale`. The
            // viewport is a whole number of game pixels.
            let [width, height] = view.map(|v| v as f32 * self.scale);
            pass.set_viewport(0.0, 0.0, width, height, 0.0, 1.0);
            draw_map(&mut pass);
            if self.shown.numbers {
                self.labels.draw(queue, &mut pass, view, pan);
            }
            let [width, height] = self.window.map(|v| v as f32);
            pass.set_viewport(0.0, 0.0, width, height, 0.0, 1.0);
            self.draw_border(queue, &mut pass);
        }
    }

    /// Draws the border of the playable area into a pass over the whole window.
    fn draw_border(&self, queue: &wgpu::Queue, pass: &mut wgpu::RenderPass) {
        if let Some((_, area)) = &self.map {
            let Bounds { min, max } = area.playable;
            let [min, max] =
                [min, max].map(|corner| to_window(self.window, self.scale, self.pan(), corner));
            self.border.draw(queue, pass, self.window, min, max);
        }
    }

    /// Lays out the numbers of the cells when they are shown and not laid out for this zoom.
    fn update_labels(&mut self, device: &wgpu::Device) {
        let times = shrunk(self.scale);
        if let Some((map, _)) = &self.map
            && self.shown.numbers
            && self.labelled != Some(times)
        {
            let labels = cell_labels(&map.map, times);
            self.labels.set_labels(device, &self.glyphs, &labels);
            self.labelled = Some(times);
        }
    }
}

/// How many times smaller than the game's pictures the map is shown; 1 when it is not smaller.
fn shrunk(scale: f32) -> u32 {
    (1.0 / scale).max(1.0) as u32
}

/// A pass over black that has a depth attachment.
fn begin_pass<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    color: &wgpu::TextureView,
    depth: &wgpu::TextureView,
) -> wgpu::RenderPass<'e> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("map"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: color,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: depth,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(1.0),
                store: wgpu::StoreOp::Discard,
            }),
            stencil_ops: None,
        }),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

/// Whether the panel leaves a window point free.
fn is_free(window: [u32; 2], shift: [f32; 2], point: [f32; 2]) -> bool {
    let free = free_area(window, shift);
    (0..2).all(|axis| {
        let centre = window[axis] as f32 / 2.0 + shift[axis];
        (point[axis] - centre).abs() < free[axis] / 2.0
    })
}

/// The size of the area beside the panel, in window pixels.
fn free_area(window: [u32; 2], shift: [f32; 2]) -> [f32; 2] {
    // The panel takes twice as much as it moves the centre by.
    std::array::from_fn(|axis| (window[axis] as f32 - 2.0 * shift[axis].abs()).max(0.0))
}

/// The cells of a map without pictures, each in the colour of its tile set.
fn plain_cells(map: &LoadedMap) -> Vec<TerrainCell> {
    let sets = Some(&map.ground.theater.sets);
    map.map
        .cells
        .iter()
        .zip(&map.cells)
        .map(|(source, cell)| TerrainCell {
            look: CellLook::Colour(mapfile::cell_colour(sets, source)),
            ..*cell
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::load::Loader;
    use crate::test_game::{map_text, write};
    use game_files::Places;

    #[test]
    fn plain_cells_keep_the_shape_of_the_map() {
        let folder = write("scene-plain", vec![]);
        let path = folder.path().join("a.map");
        std::fs::write(&path, map_text("TEMPERATE", "", &[], &[])).unwrap();
        let places = Places {
            flag: Some(folder.path().to_path_buf()),
            working_dir: folder.path().to_path_buf(),
            vera_dir: None,
        };
        let loaded = Loader::new(places).load(&path).unwrap();
        let plain = plain_cells(&loaded);
        assert_eq!(plain.len(), loaded.cells.len());
        for (plain, cell) in plain.iter().zip(&loaded.cells) {
            assert_eq!(
                (plain.x, plain.y, plain.level),
                (cell.x, cell.y, cell.level)
            );
            assert!(matches!(plain.look, CellLook::Colour(_)));
        }
    }

    #[test]
    fn the_free_area_is_what_the_panel_leaves() {
        assert_eq!(free_area([1100, 700], [130.0, 0.0]), [840.0, 700.0]);
        assert_eq!(free_area([100, 700], [130.0, 0.0]), [0.0, 700.0]);
    }

    #[test]
    fn the_panel_on_the_left_hides_what_is_under_it() {
        let (window, shift) = ([1100, 700], [130.0, 0.0]);
        for (x, free) in [(0.0, false), (259.0, false), (261.0, true), (1099.0, true)] {
            assert_eq!(is_free(window, shift, [x, 350.0]), free, "{x}");
        }
    }
}
