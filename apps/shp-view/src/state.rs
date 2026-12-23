const MIN_ZOOM: i32 = 1;
const MAX_ZOOM: i32 = 8;
const INITIAL_ZOOM: u32 = 2;
pub const DEFAULT_FPS: f32 = 15.0;

pub struct ViewerState {
    pub frame: usize,
    pub frame_count: usize,
    /// First and last frame of the playback loop, inclusive.
    pub range: (usize, usize),
    pub playing: bool,
    /// Every frame in the filmstrip as a large preview, not only the current one.
    pub previews: bool,
    pub fps: f32,
    pub zoom: u32,
    pub pan: [f32; 2],
    pub dirty: bool,
    progress: f32,
}

impl ViewerState {
    pub fn new(frame_count: usize) -> Self {
        Self {
            frame: 0,
            frame_count,
            range: (0, frame_count.saturating_sub(1)),
            playing: false,
            previews: false,
            fps: DEFAULT_FPS,
            zoom: INITIAL_ZOOM,
            pan: [0.0, 0.0],
            dirty: true,
            progress: 0.0,
        }
    }

    pub fn set_frame(&mut self, frame: usize) {
        if frame < self.frame_count && frame != self.frame {
            self.frame = frame;
            self.dirty = true;
        }
    }

    /// Steps through every frame, stopping at the first and the last.
    pub fn step(&mut self, delta: i32) {
        if self.frame_count > 0 {
            let last = self.frame_count as i64 - 1;
            let next = (self.frame as i64 + i64::from(delta)).clamp(0, last);
            self.set_frame(next as usize);
        }
    }

    pub fn set_range(&mut self, first: usize, last: usize) {
        let top = self.frame_count.saturating_sub(1);
        let first = first.min(top);
        self.range = (first, last.clamp(first, top));
    }

    /// Starts the loop at the current frame, moving its end if it would come before.
    pub fn set_loop_start(&mut self) {
        self.set_range(self.frame, self.range.1.max(self.frame));
    }

    /// Ends the loop at the current frame, moving its start if it would come after.
    pub fn set_loop_end(&mut self) {
        self.set_range(self.range.0.min(self.frame), self.frame);
    }

    pub fn reset_loop(&mut self) {
        self.set_range(0, self.frame_count.saturating_sub(1));
    }

    pub fn toggle_playing(&mut self) {
        self.playing = !self.playing;
        self.progress = 0.0;
    }

    /// Moves playback on by `seconds`, looping inside the range.
    pub fn advance(&mut self, seconds: f32) {
        if !self.playing || self.frame_count == 0 {
            return;
        }
        self.progress += seconds * self.fps;
        let (first, last) = self.range;
        let mut frame = self.frame;
        while self.progress >= 1.0 {
            self.progress -= 1.0;
            frame = if frame < first || frame >= last {
                first
            } else {
                frame + 1
            };
        }
        self.set_frame(frame);
    }

    pub fn zoom(&mut self, steps: i32) {
        let zoom = (self.zoom as i32 + steps).clamp(MIN_ZOOM, MAX_ZOOM) as u32;
        if zoom != self.zoom {
            self.zoom = zoom;
            self.dirty = true;
        }
    }

    pub fn pan_by(&mut self, dx: f32, dy: f32) {
        self.pan[0] += dx;
        self.pan[1] += dy;
    }

    pub fn reset_pan(&mut self) {
        self.pan = [0.0, 0.0];
    }
}
