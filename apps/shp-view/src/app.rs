use std::path::{Path, PathBuf};
use std::time::Instant;

use viewer::Graphics;
use voxel_bake::{GAME_PITCH, GAME_YAW, View};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::WindowId;

use crate::load::{self, Loaded};
use crate::panel::{self, Controls};
use crate::sprite;
use crate::state::ViewerState;

const NAME: &str = "shp-view";
const DROP_HINT: &str = "Drop a .shp file here";

/// An open sprite and everything that starts anew with the next one.
struct Document {
    loaded: Loaded,
    title: String,
    state: ViewerState,
    thumbnails: panel::Thumbnails,
}

impl Document {
    fn new(loaded: Loaded, path: &Path) -> Self {
        Self {
            state: ViewerState::new(loaded.file.frames.len()),
            title: format!("{NAME}: {}", path.display()),
            loaded,
            thumbnails: Default::default(),
        }
    }
}

struct App {
    document: Option<Document>,
    /// The palette given on the command line, used for every file opened.
    palette_path: Option<PathBuf>,
    cell_size: u32,
    controls: Controls,
    /// Why the last dropped file could not be opened.
    error: Option<String>,
    /// The window's minimum width in points, as last set.
    min_width: f32,
    graphics: Option<Graphics>,
    failure: Option<String>,
    drag: Option<MouseButton>,
    cursor: Option<PhysicalPosition<f64>>,
    last_tick: Instant,
}

impl App {
    /// Shows the open document in the window: its title, palette and no frame yet.
    fn show_document(&mut self) {
        let (Some(graphics), Some(document)) = (self.graphics.as_mut(), self.document.as_mut())
        else {
            return;
        };
        graphics.window.set_title(&document.title);
        graphics
            .renderer
            .set_palette(&graphics.queue, &document.loaded.palette);
        let empty = sprite::frame(&[], [0, 0], 1);
        graphics
            .renderer
            .set_frame(&graphics.device, &graphics.queue, &empty);
        document.state.dirty = true;
    }

    fn open(&mut self, path: &Path) {
        match load::open(path, self.palette_path.as_deref()) {
            Ok(loaded) => {
                self.document = Some(Document::new(loaded, path));
                self.error = None;
                self.show_document();
            }
            Err(message) => self.error = Some(message),
        }
    }

    fn redraw(&mut self) {
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_tick).as_secs_f32();
        self.last_tick = now;

        let Some(graphics) = self.graphics.as_mut() else {
            return;
        };
        let mut document = self.document.as_mut();
        if let Some(document) = document.as_mut() {
            document.state.advance(elapsed);
        }

        let mut min_width = self.min_width;
        let Some(panel) = graphics.run_ui(|ui| {
            if let Some(document) = document.as_mut() {
                let view = panel::View {
                    file: &document.loaded.file,
                    palette: &document.loaded.palette,
                    palette_name: &document.loaded.palette_name,
                };
                min_width = panel::show(
                    ui,
                    &view,
                    &mut document.state,
                    &mut self.controls,
                    &mut document.thumbnails,
                );
            }
            let hint = document.is_none().then_some(DROP_HINT);
            viewer::notice(ui, hint, self.error.as_deref());
        }) else {
            return;
        };
        // The playback controls stay on one line: the window cannot be made narrower.
        let min_width = min_width.max(viewer::MIN_WINDOW[0]);
        if (min_width - self.min_width).abs() > 0.5 {
            self.min_width = min_width;
            let size = LogicalSize::new(min_width.ceil(), viewer::MIN_WINDOW[1]);
            graphics.window.set_min_inner_size(Some(size));
        }

        let (mut zoom, mut pan, mut playing) = (1, [0.0, 0.0], false);
        if let Some(document) = document {
            let file = &document.loaded.file;
            let state = &mut document.state;
            if state.dirty {
                if let Some(canvas) = file.canvas(state.frame) {
                    let size = [file.width, file.height];
                    let frame = sprite::frame(&canvas, size, state.zoom);
                    graphics
                        .renderer
                        .set_frame(&graphics.device, &graphics.queue, &frame);
                }
                state.dirty = false;
            }
            (zoom, pan, playing) = (state.zoom, state.pan, state.playing);
        }

        let scene = gfx::Scene {
            view: View {
                yaw: GAME_YAW,
                pitch: GAME_PITCH,
                facing: 0,
                pixels_per_voxel: zoom,
                ramp: 0,
            },
            pan: [pan[0] + panel.shift[0], pan[1] + panel.shift[1]],
            viewport: graphics.viewport(),
            cell_size: self.cell_size,
            light_dir: sprite::LIGHT_FROM_ABOVE,
            team_color: self.controls.team_color(),
            remap: self.controls.remap,
        };
        graphics.present(panel, &scene);
        if playing {
            graphics.window.request_redraw();
        }
    }

    /// Keys are matched by position, so controls work the same on every keyboard layout.
    fn on_key(&mut self, event_loop: &ActiveEventLoop, key: PhysicalKey) {
        let PhysicalKey::Code(code) = key else {
            return;
        };
        if code == KeyCode::Escape {
            event_loop.exit();
        }
        let Some(document) = self.document.as_mut() else {
            return;
        };
        let state = &mut document.state;
        match code {
            KeyCode::ArrowLeft => state.step(-1),
            KeyCode::ArrowRight => state.step(1),
            KeyCode::Space => state.toggle_playing(),
            KeyCode::Home => state.set_frame(0),
            KeyCode::End => state.set_frame(state.frame_count.saturating_sub(1)),
            KeyCode::KeyC => state.reset_pan(),
            KeyCode::BracketLeft => state.set_loop_start(),
            KeyCode::BracketRight => state.set_loop_end(),
            _ => {}
        }
    }

    fn on_cursor(&mut self, position: PhysicalPosition<f64>) {
        if let (Some(MouseButton::Left | MouseButton::Middle), Some(last), Some(document)) =
            (self.drag, self.cursor, self.document.as_mut())
        {
            document
                .state
                .pan_by((position.x - last.x) as f32, (position.y - last.y) as f32);
        }
        self.cursor = Some(position);
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.graphics.is_some() {
            return;
        }
        match Graphics::new(event_loop, NAME) {
            Ok(graphics) => {
                graphics.window.request_redraw();
                self.graphics = Some(graphics);
                self.show_document();
            }
            Err(message) => {
                self.failure = Some(message);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(graphics) = self.graphics.as_mut() else {
            return;
        };
        if matches!(event, WindowEvent::RedrawRequested) {
            self.redraw();
            return;
        }
        let consumed = graphics.on_window_event(&event);

        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::DroppedFile(path) => self.open(&path),
            WindowEvent::Resized(size) => graphics.resize(size.width, size.height),
            WindowEvent::CursorMoved { position, .. } => self.on_cursor(position),
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button,
                ..
            } if self.drag == Some(button) => self.drag = None,
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button,
                ..
            } if !consumed => self.drag = Some(button),
            WindowEvent::MouseWheel { delta, .. } if !consumed => {
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(position) => position.y as f32,
                };
                if let Some(document) = self.document.as_mut()
                    && lines != 0.0
                {
                    document.state.zoom(lines.signum() as i32);
                }
            }
            WindowEvent::KeyboardInput { event: key, .. }
                if !consumed && key.state == ElementState::Pressed =>
            {
                self.on_key(event_loop, key.physical_key);
            }
            _ => {}
        }
    }
}

/// Runs the window, with `file` open when one was named on the command line.
pub fn run(
    file: Option<(Loaded, PathBuf)>,
    palette_path: Option<PathBuf>,
    cell_size: u32,
) -> Result<(), String> {
    let event_loop = EventLoop::new().map_err(|e| format!("failed to open the display: {e}"))?;
    let mut app = App {
        document: file.map(|(loaded, path)| Document::new(loaded, &path)),
        palette_path,
        cell_size,
        controls: Controls::default(),
        error: None,
        min_width: 0.0,
        graphics: None,
        failure: None,
        drag: None,
        cursor: None,
        last_tick: Instant::now(),
    };
    event_loop
        .run_app(&mut app)
        .map_err(|e| format!("the event loop failed: {e}"))?;
    app.failure.map_or(Ok(()), Err)
}
