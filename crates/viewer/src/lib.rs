//! Window, graphics device and side panel shared by the asset viewers.

use std::sync::Arc;

use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::window::Window;

pub const UI_FONT: &str = "Ubuntu-Light";

/// The smallest window, in points, that keeps a viewer's panels usable. A viewer may
/// raise it when its own controls need more.
pub const MIN_WINDOW: [f32; 2] = [640.0, 320.0];

/// egui's bundled fonts with Ubuntu as the text font of every family.
pub fn project_fonts() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    for names in fonts.families.values_mut() {
        names.retain(|name| name != "Hack" && name != UI_FONT);
        names.insert(0, UI_FONT.to_owned());
    }
    fonts.font_data.remove("Hack");
    fonts
}

/// `[v] apply (●)`: whether to paint in the team colour, and the colour as a round
/// swatch that opens a colour picker.
pub fn team_colour_row(ui: &mut egui::Ui, enabled: &mut bool, colour: &mut [u8; 3]) {
    ui.horizontal(|ui| {
        ui.checkbox(enabled, "apply");
        let size = ui.spacing().interact_size.y;
        let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
        let popup_id = response.id.with("picker");
        let open = egui::Popup::is_id_open(ui.ctx(), popup_id);
        let stroke = ui.style().interact_selectable(&response, open).fg_stroke;
        let [r, g, b] = *colour;
        let fill = egui::Color32::from_rgb(r, g, b);
        ui.painter()
            .circle(rect.center(), size / 2.0 - 1.0, fill, stroke);
        egui::Popup::menu(&response)
            .id(popup_id)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.spacing_mut().slider_width = 275.0;
                let mut picked = fill;
                let alpha = egui::widgets::color_picker::Alpha::Opaque;
                if egui::widgets::color_picker::color_picker_color32(ui, &mut picked, alpha) {
                    *colour = [picked.r(), picked.g(), picked.b()];
                }
            });
        response.on_hover_text("Choose the team colour");
    });
}

/// Text over the scene: `hint` in the middle of the window, `error` under its top edge.
pub fn notice(ui: &mut egui::Ui, hint: Option<&str>, error: Option<&str>) {
    let area = |id: &str, align, offset: f32, text: egui::RichText| {
        egui::Area::new(egui::Id::unique(id))
            .anchor(align, [0.0, offset])
            .interactable(false)
            .show(ui.ctx(), |ui| ui.label(text));
    };
    if let Some(hint) = hint {
        let text = egui::RichText::new(hint).heading();
        area("hint", egui::Align2::CENTER_CENTER, 0.0, text);
    }
    if let Some(error) = error {
        let text = egui::RichText::new(error).color(ui.visuals().error_fg_color);
        area("error", egui::Align2::CENTER_TOP, 8.0, text);
    }
}

pub fn surface_size_valid(width: u32, height: u32) -> bool {
    width > 0 && height > 0
}

pub struct Graphics {
    pub window: Arc<Window>,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub renderer: gfx::Renderer,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    depth_view: wgpu::TextureView,
    egui_state: egui_winit::State,
    egui_renderer: egui_wgpu::Renderer,
}

/// What the side panel produced this frame, to be drawn over the scene.
pub struct Panel {
    output: egui::FullOutput,
    /// How far, in pixels, to shift the scene to centre it in the area panels leave free.
    pub shift: [f32; 2],
}

fn create_depth_view(device: &wgpu::Device, width: u32, height: u32) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("depth"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: gfx::DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

impl Graphics {
    pub fn new(event_loop: &ActiveEventLoop, title: &str) -> Result<Self, String> {
        let attributes = Window::default_attributes()
            .with_title(title)
            .with_inner_size(LogicalSize::new(1100.0, 720.0))
            .with_min_inner_size(LogicalSize::new(MIN_WINDOW[0], MIN_WINDOW[1]));
        let window = Arc::new(
            event_loop
                .create_window(attributes)
                .map_err(|e| format!("failed to create the window: {e}"))?,
        );
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle(
            Box::new(event_loop.owned_display_handle()),
        ));
        let surface = instance
            .create_surface(window.clone())
            .map_err(|e| format!("failed to create the surface: {e}"))?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .map_err(|e| format!("no suitable graphics adapter: {e}"))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_limits: adapter.limits(),
            ..Default::default()
        }))
        .map_err(|e| format!("failed to open the graphics device: {e}"))?;

        // Palette colours are display values, so they must not be sRGB-encoded again.
        let capabilities = surface.get_capabilities(&adapter);
        let format = capabilities
            .formats
            .iter()
            .copied()
            .find(|format| !format.is_srgb())
            .or_else(|| capabilities.formats.first().copied())
            .ok_or("the surface supports no formats")?;
        let size = window.inner_size();
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            color_space: wgpu::SurfaceColorSpace::Auto,
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 2,
            alpha_mode: capabilities.alpha_modes[0],
            view_formats: vec![],
        };
        surface.configure(&device, &config);
        let depth_view = create_depth_view(&device, config.width, config.height);

        let renderer = gfx::Renderer::new(&device, format);
        let context = egui::Context::default();
        context.set_fonts(project_fonts());
        let egui_state = egui_winit::State::new(
            context,
            egui::ViewportId::ROOT,
            event_loop,
            Some(window.scale_factor() as f32),
            None,
            Some(device.limits().max_texture_dimension_2d as usize),
        );
        let egui_renderer =
            egui_wgpu::Renderer::new(&device, format, egui_wgpu::RendererOptions::default());
        Ok(Self {
            window,
            device,
            queue,
            renderer,
            surface,
            config,
            depth_view,
            egui_state,
            egui_renderer,
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if !surface_size_valid(width, height) {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.reconfigure();
    }

    fn reconfigure(&mut self) {
        self.surface.configure(&self.device, &self.config);
        self.depth_view = create_depth_view(&self.device, self.config.width, self.config.height);
    }

    /// The colour format of the window's surface.
    pub fn color_format(&self) -> wgpu::TextureFormat {
        self.config.format
    }

    pub fn viewport(&self) -> [u32; 2] {
        [self.config.width, self.config.height]
    }

    /// Passes the event to egui and asks for a redraw; true when egui used it.
    pub fn on_window_event(&mut self, event: &WindowEvent) -> bool {
        let response = self.egui_state.on_window_event(&self.window, event);
        self.window.request_redraw();
        response.consumed
    }

    /// Runs the panel UI; `None` while the window has no area to draw into.
    pub fn run_ui(&mut self, mut add: impl FnMut(&mut egui::Ui)) -> Option<Panel> {
        let size = self.window.inner_size();
        if !surface_size_valid(size.width, size.height) {
            return None;
        }
        let input = self.egui_state.take_egui_input(&self.window);
        let context = self.egui_state.egui_ctx().clone();
        // The area the panels leave free in this frame; the context only knows the last one,
        // which on the first frame has no panels yet.
        let mut free = context.viewport_rect();
        let mut output = context.run_ui(input, |ui| {
            add(ui);
            free = ui.available_rect_before_wrap();
        });
        let platform = std::mem::take(&mut output.platform_output);
        self.egui_state
            .handle_platform_output(&self.window, platform);
        let offset = free.center() - context.viewport_rect().center();
        let scale = context.pixels_per_point();
        Some(Panel {
            output,
            shift: [offset.x * scale, offset.y * scale],
        })
    }

    /// Draws the scene, then the panel over it, and presents the result.
    pub fn present(&mut self, panel: Panel, scene: &gfx::Scene) {
        self.present_with(panel, |renderer, device, queue, encoder, color, depth| {
            renderer.draw(device, queue, encoder, color, depth, scene)
        });
    }

    /// Like `present`, but `draw` records the scene into the frame's colour and depth views.
    pub fn present_with(
        &mut self,
        panel: Panel,
        draw: impl FnOnce(
            &mut gfx::Renderer,
            &wgpu::Device,
            &wgpu::Queue,
            &mut wgpu::CommandEncoder,
            &wgpu::TextureView,
            &wgpu::TextureView,
        ),
    ) {
        // Texture updates must be applied even when this frame cannot be drawn,
        // or egui loses them and panics when they are dropped.
        let mut output = panel.output;
        let mut textures = std::mem::take(&mut output.textures_delta);
        for (id, deltas) in &textures.set {
            for delta in deltas {
                self.egui_renderer
                    .update_texture(&self.device, &self.queue, *id, delta);
            }
        }
        self.draw(output, draw);
        for id in &textures.free {
            self.egui_renderer.free_texture(id);
        }
        textures.clear();
    }

    fn draw(
        &mut self,
        output: egui::FullOutput,
        draw_scene: impl FnOnce(
            &mut gfx::Renderer,
            &wgpu::Device,
            &wgpu::Queue,
            &mut wgpu::CommandEncoder,
            &wgpu::TextureView,
            &wgpu::TextureView,
        ),
    ) {
        let texture = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture)
            | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.reconfigure();
                self.window.request_redraw();
                return;
            }
            wgpu::CurrentSurfaceTexture::Timeout
            | wgpu::CurrentSurfaceTexture::Occluded
            | wgpu::CurrentSurfaceTexture::Validation => return,
        };
        let view = texture.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        draw_scene(
            &mut self.renderer,
            &self.device,
            &self.queue,
            &mut encoder,
            &view,
            &self.depth_view,
        );

        let context = self.egui_state.egui_ctx().clone();
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [self.config.width, self.config.height],
            pixels_per_point: output.pixels_per_point,
        };
        let jobs = context.tessellate(output.shapes, output.pixels_per_point);
        let extra = self.egui_renderer.update_buffers(
            &self.device,
            &self.queue,
            &mut encoder,
            &jobs,
            &screen,
        );
        {
            let mut pass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("egui"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                })
                .forget_lifetime();
            self.egui_renderer.render(&mut pass, &jobs, &screen);
        }
        self.queue
            .submit(extra.into_iter().chain([encoder.finish()]));
        self.queue.present(texture);

        let repaint_now = output
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .is_some_and(|viewport| viewport.repaint_delay.is_zero());
        if repaint_now {
            self.window.request_redraw();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ubuntu_is_the_only_text_font() {
        let fonts = project_fonts();
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            let names = &fonts.families[&family];
            assert_eq!(names[0], UI_FONT);
            assert!(!names.iter().any(|name| name.starts_with("Hack")));
        }
    }

    #[test]
    fn panel_font_covers_ui_text() {
        let context = egui::Context::default();
        context.set_fonts(project_fonts());
        let mut output = context.run_ui(egui::RawInput::default(), |_| {});
        output.textures_delta.clear();
        let font = egui::FontId::proportional(14.0);
        let text = "Sections: 1, size 77×29×33, yaw 45°, 16–31";
        assert!(context.fonts_mut(|fonts| fonts.has_glyphs(&font, text)));
    }

    #[test]
    fn zero_window_is_invalid() {
        assert!(!surface_size_valid(0, 600));
        assert!(!surface_size_valid(800, 0));
        assert!(surface_size_valid(800, 600));
    }
}
