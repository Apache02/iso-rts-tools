//! The window: opening maps, the mouse and the keyboard.

use std::path::PathBuf;
use std::time::Instant;

use game_files::{Places, locate};
use viewer::Graphics;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::WindowId;

use crate::camera::{PAN_SPEED, wheel_notches};
use crate::minimap::MinimapView;
use crate::panel;
use crate::scene::Scene;
use crate::worker::{Loaded, Loads, Worker};

const NAME: &str = "map-view";
const DROP_HINT: &str = "Drop a .map, .mpr, .yrm, .mmx or .yro file here";
const LOADING_HINT: &str = "Loading…";
/// How many pixels of a touchpad's scrolling make one notch of a wheel.
const PIXELS_PER_NOTCH: f32 = 50.0;
/// The longest time between two frames, in seconds, that held keys pan for.
const LONGEST_STEP: f32 = 0.1;

/// The keys that pan while held, and the way each moves the map.
const PAN_KEYS: [(KeyCode, [f32; 2]); 4] = [
    (KeyCode::ArrowLeft, [1.0, 0.0]),
    (KeyCode::ArrowRight, [-1.0, 0.0]),
    (KeyCode::ArrowUp, [0.0, 1.0]),
    (KeyCode::ArrowDown, [0.0, -1.0]),
];

struct App {
    worker: Worker,
    loads: Loads,
    /// Why the last map could not be opened, or that the game was not found.
    error: Option<String>,
    window: Option<(Graphics, Scene)>,
    minimap: MinimapView,
    failure: Option<String>,
    /// Whether the middle button drags the map.
    drag: bool,
    /// Where the right button went down, while it is held: the centre of its scrolling.
    scroll_anchor: Option<[f32; 2]>,
    cursor: Option<[f32; 2]>,
    /// The part of a notch the wheel has turned.
    wheel_rest: f32,
    /// Which of [`PAN_KEYS`] are held.
    held: [bool; PAN_KEYS.len()],
    /// When the last frame was drawn, if keys or the right button were moving the view then.
    last_tick: Option<Instant>,
}

impl App {
    fn open(&mut self, path: PathBuf) {
        self.worker.load(self.loads.request(), path);
    }

    fn redraw(&mut self) {
        let now = Instant::now();
        let elapsed = self.last_tick.map_or(0.0, |last| {
            now.duration_since(last).as_secs_f32().min(LONGEST_STEP)
        });
        let Some((graphics, scene)) = self.window.as_mut() else {
            return;
        };
        for (_, way) in PAN_KEYS
            .iter()
            .zip(self.held)
            .filter_map(|(key, held)| held.then_some(key))
        {
            scene.pan_by(way.map(|axis| axis * PAN_SPEED * elapsed));
        }
        let mut moving = self.held.contains(&true);
        if let (Some(anchor), Some(cursor)) = (self.scroll_anchor, self.cursor) {
            moving |= scene.scroll(anchor, cursor, elapsed);
        }
        self.last_tick = moving.then_some(now);
        // What the interface draws over the map goes by the view before the map is drawn.
        scene.hold();

        let was_shown = scene.shown;
        let mut shown = was_shown;
        let cell = self.cursor.and_then(|cursor| scene.cell_at(cursor));
        let hint = if self.loads.pending() {
            Some(LOADING_HINT)
        } else {
            scene.map().is_none().then_some(DROP_HINT)
        };
        let seen = scene.seen();
        let mut pressed = None;
        let Some(panel) = graphics.run_ui(|ui| {
            if let Some(map) = scene.map() {
                pressed = panel::show(ui, scene, map, &mut self.minimap, cell, &mut shown);
                scene.draw_waypoints(&ui.painter_at(ui.available_rect_before_wrap()));
            }
            viewer::notice(ui, hint, self.error.as_deref());
            if self.scroll_anchor.is_some() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::AllScroll);
            }
        }) else {
            return;
        };
        if shown != was_shown {
            scene.shown = shown;
            scene.update_sprites(&graphics.device);
        }
        if let Some(point) = pressed {
            scene.look_at(point);
        }
        scene.set_view(graphics.viewport(), panel.shift);
        // The interface has just shown where the view was, or what was shown.
        let is_outdated = scene.seen() != seen || shown != was_shown;
        graphics.present_with(panel, |_, device, queue, encoder, color, depth| {
            scene.draw(device, queue, encoder, color, depth);
        });
        if moving || is_outdated {
            graphics.window.request_redraw();
        }
    }

    /// Keys are matched by position, so controls work the same on every keyboard layout.
    fn on_key(&mut self, event_loop: &ActiveEventLoop, key: PhysicalKey, pressed: bool) {
        if pressed && key == KeyCode::Escape {
            event_loop.exit();
        }
        if let Some(index) = PAN_KEYS.iter().position(|(code, _)| key == *code) {
            self.held[index] = pressed;
        }
    }

    fn on_cursor(&mut self, position: PhysicalPosition<f64>) {
        let position = [position.x as f32, position.y as f32];
        if let (true, Some(last), Some((_, scene))) = (self.drag, self.cursor, self.window.as_mut())
        {
            scene.pan_by([position[0] - last[0], position[1] - last[1]]);
        }
        self.cursor = Some(position);
    }

    fn on_wheel(&mut self, delta: MouseScrollDelta) {
        let (amount, per_notch) = match delta {
            MouseScrollDelta::LineDelta(_, y) => (y, 1.0),
            MouseScrollDelta::PixelDelta(position) => (position.y as f32, PIXELS_PER_NOTCH),
        };
        // The rest is kept in notches, as a mouse and a touchpad may take turns.
        let notches = wheel_notches(&mut self.wheel_rest, amount / per_notch, 1.0);
        if let (Some(cursor), Some((_, scene))) = (self.cursor, self.window.as_mut())
            && notches != 0
        {
            scene.zoom(notches, cursor);
        }
    }
}

impl ApplicationHandler<Loaded> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        match Graphics::new(event_loop, NAME) {
            Ok(graphics) => {
                let mut scene = Scene::new(&graphics.device, graphics.color_format());
                scene.set_view(graphics.viewport(), [0.0, 0.0]);
                graphics.window.request_redraw();
                self.window = Some((graphics, scene));
            }
            Err(message) => {
                self.failure = Some(message);
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, loaded: Loaded) {
        if !self.loads.finish(loaded.number) {
            return;
        }
        let Some((graphics, scene)) = self.window.as_mut() else {
            return;
        };
        match loaded.result {
            Ok(map) => {
                for problem in &map.problems {
                    eprintln!("{}: {problem}", loaded.path.display());
                }
                let title = format!("{NAME}: {}", loaded.path.display());
                graphics.window.set_title(&title);
                scene.set_map(&graphics.device, &graphics.queue, map);
                self.minimap = MinimapView::default();
                self.error = None;
            }
            Err(message) => self.error = Some(message),
        }
        graphics.window.request_redraw();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some((graphics, _)) = self.window.as_mut() else {
            return;
        };
        if matches!(event, WindowEvent::RedrawRequested) {
            self.redraw();
            return;
        }
        let consumed = graphics.on_window_event(&event);

        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::DroppedFile(path) => self.open(path),
            WindowEvent::Resized(size) => graphics.resize(size.width, size.height),
            WindowEvent::CursorMoved { position, .. } => self.on_cursor(position),
            WindowEvent::CursorLeft { .. } if !self.drag && self.scroll_anchor.is_none() => {
                self.cursor = None;
            }
            WindowEvent::Focused(false) => {
                self.held = Default::default();
                self.drag = false;
                self.scroll_anchor = None;
            }
            WindowEvent::MouseInput { state, button, .. } => {
                // A release counts over the panel too.
                let pressed = state == ElementState::Pressed;
                if !(pressed && consumed) {
                    match button {
                        MouseButton::Middle => self.drag = pressed,
                        MouseButton::Right => {
                            self.scroll_anchor = self.cursor.filter(|_| pressed);
                        }
                        _ => {}
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } if !consumed => self.on_wheel(delta),
            WindowEvent::KeyboardInput { event: key, .. } => {
                let pressed = key.state == ElementState::Pressed;
                if !(pressed && consumed) {
                    self.on_key(event_loop, key.physical_key, pressed);
                }
            }
            _ => {}
        }
    }
}

/// Runs the window, opening `file` when one is given.
pub fn run(file: Option<PathBuf>, places: Places) -> Result<(), String> {
    let event_loop = EventLoop::<Loaded>::with_user_event()
        .build()
        .map_err(|e| format!("failed to open the display: {e}"))?;
    let error = locate(&places).err().map(|e| e.to_string());
    let proxy = event_loop.create_proxy();
    let worker = Worker::start(places, move |loaded| {
        // The window may be closed already.
        let _ = proxy.send_event(loaded);
    });
    let mut app = App {
        worker,
        loads: Loads::default(),
        error,
        window: None,
        minimap: MinimapView::default(),
        failure: None,
        drag: false,
        scroll_anchor: None,
        cursor: None,
        wheel_rest: 0.0,
        held: Default::default(),
        last_tick: None,
    };
    if let Some(file) = file {
        app.open(file);
    }
    event_loop
        .run_app(&mut app)
        .map_err(|e| format!("the event loop failed: {e}"))?;
    app.failure.map_or(Ok(()), Err)
}
