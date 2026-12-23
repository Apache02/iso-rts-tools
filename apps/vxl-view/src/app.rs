use std::path::{Path, PathBuf};
use std::time::Instant;

use viewer::Graphics;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::WindowId;

use crate::load::{self, Loaded};
use crate::panel::{self, Controls};
use crate::state::ViewerState;

const NAME: &str = "vxl-view";
const DROP_HINT: &str = "Drop a .vxl file here";

/// An open model and everything that starts anew with the next one.
struct Document {
    loaded: Loaded,
    title: String,
    prepared: voxel_bake::Prepared,
    state: ViewerState,
}

impl Document {
    fn new(loaded: Loaded, path: &Path) -> Self {
        Self {
            prepared: voxel_bake::prepare(&loaded.model),
            state: ViewerState::new(loaded.model.sections.len()),
            title: format!("{NAME}: {}", path.display()),
            loaded,
        }
    }
}

struct App {
    document: Option<Document>,
    /// The palette given on the command line, used for every file opened.
    palette_path: Option<PathBuf>,
    controls: Controls,
    cell_size: u32,
    /// Why the last dropped file could not be opened.
    error: Option<String>,
    bake_ms: f32,
    graphics: Option<Graphics>,
    failure: Option<String>,
    drag: Option<MouseButton>,
    cursor: Option<PhysicalPosition<f64>>,
}

impl App {
    /// Shows the open document in the window: its title and palette.
    fn show_document(&mut self) {
        let (Some(graphics), Some(document)) = (self.graphics.as_mut(), self.document.as_mut())
        else {
            return;
        };
        graphics.window.set_title(&document.title);
        graphics
            .renderer
            .set_palette(&graphics.queue, &document.loaded.palette);
        document.state.dirty = true;
    }

    fn open(&mut self, path: &Path) {
        match load::load(path, self.palette_path.as_deref()) {
            Ok(loaded) => {
                self.document = Some(Document::new(loaded, path));
                self.error = None;
                self.show_document();
            }
            Err(message) => self.error = Some(message),
        }
    }

    fn redraw(&mut self) {
        let Some(graphics) = self.graphics.as_mut() else {
            return;
        };
        let mut document = self.document.as_mut();
        let Some(panel) = graphics.run_ui(|ui| {
            if let Some(document) = document.as_mut() {
                panel::show(
                    ui,
                    &document.loaded,
                    &mut document.state,
                    &mut self.controls,
                    self.bake_ms,
                );
            }
            let hint = document.is_none().then_some(DROP_HINT);
            viewer::notice(ui, hint, self.error.as_deref());
        }) else {
            return;
        };

        // Without a model there is only the grid, seen as a new model would be.
        let mut view = ViewerState::new(0).view;
        let (mut pan, mut remap) = ([0.0, 0.0], (16, 31));
        if let Some(document) = document {
            let state = &mut document.state;
            if state.dirty {
                let started = Instant::now();
                let frame = voxel_bake::bake(&document.prepared, &state.visible, state.view);
                self.bake_ms = started.elapsed().as_secs_f32() * 1000.0;
                graphics
                    .renderer
                    .set_frame(&graphics.device, &graphics.queue, &frame);
                state.dirty = false;
            }
            (view, pan, remap) = (state.view, state.pan, document.loaded.model.remap);
        }

        let scene = gfx::Scene {
            view,
            pan: [pan[0] + panel.shift[0], pan[1] + panel.shift[1]],
            viewport: graphics.viewport(),
            cell_size: self.cell_size,
            light_dir: self.controls.light_dir(),
            team_color: self.controls.team_color(),
            remap,
        };
        graphics.present(panel, &scene);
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
        match code {
            KeyCode::ArrowLeft => document.state.rotate_facing(-1),
            KeyCode::ArrowRight => document.state.rotate_facing(1),
            KeyCode::Home => document.state.reset_view(),
            _ => {}
        }
    }

    fn on_cursor(&mut self, position: PhysicalPosition<f64>) {
        if let (Some(button), Some(last), Some(document)) =
            (self.drag, self.cursor, self.document.as_mut())
        {
            let (dx, dy) = ((position.x - last.x) as f32, (position.y - last.y) as f32);
            match button {
                MouseButton::Left => document.state.orbit(dx, dy),
                MouseButton::Middle => document.state.pan_by(dx, dy),
                _ => {}
            }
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
        controls: Controls::default(),
        cell_size,
        error: None,
        bake_ms: 0.0,
        graphics: None,
        failure: None,
        drag: None,
        cursor: None,
    };
    event_loop
        .run_app(&mut app)
        .map_err(|e| format!("the event loop failed: {e}"))?;
    app.failure.map_or(Ok(()), Err)
}
