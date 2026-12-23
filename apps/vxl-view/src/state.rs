use voxel_bake::{FACINGS, GAME_PITCH, GAME_YAW, View};

const MIN_PITCH_DEGREES: f32 = 5.0;
const MAX_PITCH_DEGREES: f32 = 85.0;
const MIN_ZOOM: i32 = 1;
const MAX_ZOOM: i32 = 8;
const INITIAL_ZOOM: u32 = 3;
const RADIANS_PER_PIXEL: f32 = 0.01;

pub struct ViewerState {
    pub view: View,
    pub visible: Vec<bool>,
    pub pan: [f32; 2],
    pub dirty: bool,
}

impl ViewerState {
    pub fn new(section_count: usize) -> Self {
        Self {
            view: View {
                yaw: GAME_YAW,
                pitch: GAME_PITCH,
                facing: 0,
                pixels_per_voxel: INITIAL_ZOOM,
                ramp: 0,
            },
            visible: vec![true; section_count],
            pan: [0.0, 0.0],
            dirty: true,
        }
    }

    pub fn rotate_facing(&mut self, delta: i32) {
        self.view.facing = (self.view.facing as i32 + delta).rem_euclid(FACINGS as i32) as u8;
        self.dirty = true;
    }

    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.view.yaw -= dx * RADIANS_PER_PIXEL;
        self.view.pitch = (self.view.pitch + dy * RADIANS_PER_PIXEL).clamp(
            MIN_PITCH_DEGREES.to_radians(),
            MAX_PITCH_DEGREES.to_radians(),
        );
        self.dirty = true;
    }

    pub fn zoom(&mut self, steps: i32) {
        self.view.pixels_per_voxel =
            (self.view.pixels_per_voxel as i32 + steps).clamp(MIN_ZOOM, MAX_ZOOM) as u32;
        self.dirty = true;
    }

    pub fn pan_by(&mut self, dx: f32, dy: f32) {
        self.pan[0] += dx;
        self.pan[1] += dy;
    }

    pub fn reset_view(&mut self) {
        self.view.yaw = GAME_YAW;
        self.view.pitch = GAME_PITCH;
        self.dirty = true;
    }

    pub fn set_section(&mut self, index: usize, on: bool) {
        if let Some(slot) = self.visible.get_mut(index) {
            *slot = on;
            self.dirty = true;
        }
    }
}
