use egui::{Color32, Rect, Sense, Stroke, StrokeKind, Vec2, pos2, vec2};

use crate::state::ViewerState;

/// The current frame's card in the filmstrip; every card keeps a 3:4 shape.
const CURRENT_CARD: Vec2 = vec2(72.0, 96.0);
const OTHER_CARD: Vec2 = vec2(18.0, 24.0);
const CARD_GAP: f32 = 4.0;
const ICON_BUTTON: Vec2 = vec2(28.0, 22.0);
/// Play is the main control, so it is larger than the step buttons beside it.
const PLAY_SCALE: f32 = 1.5;
/// How far the loop background reaches above and below the current card.
const LOOP_PAD: f32 = 4.0;

pub struct Controls {
    pub team_enabled: bool,
    pub team: [u8; 3],
    /// First and last palette index painted in the team colour.
    pub remap: (u8, u8),
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            team_enabled: false,
            team: [224, 64, 48],
            remap: (16, 31),
        }
    }
}

impl Controls {
    pub fn team_color(&self) -> Option<[u8; 3]> {
        self.team_enabled.then_some(self.team)
    }
}

/// The current frame as an egui texture, rebuilt when the frame changes.
pub struct Thumbnail {
    frame: usize,
    texture: egui::TextureHandle,
}

/// Frame textures for the filmstrip: the current frame's, and every frame's for previews.
#[derive(Default)]
pub struct Thumbnails {
    current: Option<Thumbnail>,
    /// One per frame, `None` for an empty frame; built the first time previews are shown.
    all: Option<Vec<Option<egui::TextureHandle>>>,
}

/// A frame card: the frame fitted inside a dark 3:4 card with a border.
fn draw_card(
    painter: &egui::Painter,
    visuals: &egui::Visuals,
    rect: Rect,
    texture: Option<&egui::TextureHandle>,
    size: [u16; 2],
    border: Stroke,
) {
    painter.rect_filled(rect, 3.0, visuals.extreme_bg_color);
    if let Some(texture) = texture {
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        painter.image(
            texture.id(),
            fit(rect.shrink(4.0), size),
            uv,
            Color32::WHITE,
        );
    }
    painter.rect_stroke(rect, 3.0, border, StrokeKind::Inside);
}

/// Canvas indices as colours, with index 0 transparent.
pub fn canvas_image(canvas: &[u8], size: [u16; 2], palette: &palette::Palette) -> egui::ColorImage {
    let rgba: Vec<u8> = canvas
        .iter()
        .flat_map(|&index| {
            let [r, g, b] = palette[usize::from(index)];
            [r, g, b, if index == 0 { 0 } else { 255 }]
        })
        .collect();
    egui::ColorImage::from_rgba_unmultiplied(size.map(usize::from), &rgba)
}

/// The largest rectangle with the image's shape that fits in `area`, centred.
pub fn fit(area: Rect, size: [u16; 2]) -> Rect {
    let [width, height] = size.map(|v| f32::from(v.max(1)));
    let scale = (area.width() / width).min(area.height() / height);
    Rect::from_center_size(area.center(), vec2(width * scale, height * scale))
}

fn frame_kind(frame: &shp::Frame) -> &'static str {
    if frame.pixels.is_empty() {
        "empty"
    } else if frame.flags & shp::FLAG_RLE != 0 {
        "zero runs"
    } else {
        "raw"
    }
}

pub struct View<'a> {
    pub file: &'a shp::Shp,
    pub palette: &'a palette::Palette,
    pub palette_name: &'a str,
}

pub fn show(
    ui: &mut egui::Ui,
    view: &View,
    state: &mut ViewerState,
    controls: &mut Controls,
    thumbnails: &mut Thumbnails,
) -> f32 {
    // The playback panel spans the whole width; the sidebar sits above it.
    let min_width = playback_panel(ui, view, state, thumbnails);
    side_panel(ui, view, state, controls);
    min_width
}

fn side_panel(ui: &mut egui::Ui, view: &View, state: &mut ViewerState, controls: &mut Controls) {
    egui::Panel::left("info")
        .default_size(240.0)
        .show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                sidebar(ui, view, state, controls);
            });
        });
}

fn sidebar(ui: &mut egui::Ui, view: &View, state: &mut ViewerState, controls: &mut Controls) {
    sprite_info(ui, view, state);
    frame_info(ui, view, state);
    team_colour(ui, controls);
}

fn sprite_info(ui: &mut egui::Ui, view: &View, state: &ViewerState) {
    let file = view.file;
    ui.heading("Sprite");
    ui.label(format!("Canvas: {}×{}", file.width, file.height));
    ui.label(format!("Frames: {}", file.frames.len()));
    if file.frames.len().is_multiple_of(2) && !file.frames.is_empty() {
        ui.label(format!(
            "Shadows, if any: frames {}–{}",
            file.frames.len() / 2,
            file.frames.len() - 1
        ));
    }
    ui.label(format!("Palette: {}", view.palette_name));
    ui.label(format!("Zoom: {}×", state.zoom));
}

fn frame_info(ui: &mut egui::Ui, view: &View, state: &ViewerState) {
    if let Some(frame) = view.file.frames.get(state.frame) {
        ui.separator();
        ui.heading(format!("Frame {}", state.frame));
        ui.label(format!("Position: {}, {}", frame.x, frame.y));
        ui.label(format!("Size: {}×{}", frame.width, frame.height));
        ui.label(format!(
            "Storage: {} (flags {})",
            frame_kind(frame),
            frame.flags
        ));
        let [r, g, b] = frame.radar_color;
        ui.horizontal(|ui| {
            ui.label("Radar colour:");
            let (rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
            ui.painter()
                .rect_filled(rect, 2.0, Color32::from_rgb(r, g, b));
        });
    }
}

fn team_colour(ui: &mut egui::Ui, controls: &mut Controls) {
    ui.separator();
    ui.heading("Team colour");
    viewer::team_colour_row(ui, &mut controls.team_enabled, &mut controls.team);
    let (mut start, mut end) = controls.remap;
    ui.add(egui::Slider::new(&mut start, 0..=255).text("first index"));
    ui.add(egui::Slider::new(&mut end, 0..=255).text("last index"));
    controls.remap = (start, end.max(start));
}

fn playback_panel(
    ui: &mut egui::Ui,
    view: &View,
    state: &mut ViewerState,
    thumbnails: &mut Thumbnails,
) -> f32 {
    let panel = egui::Panel::bottom("playback").show(ui, |ui| {
        let margins = ui.ctx().viewport_rect().width() - ui.available_width();
        ui.add_space(4.0);
        let row = controls_row(ui, state);
        ui.add_space(4.0);
        egui::ScrollArea::horizontal().show(ui, |ui| {
            // The strip only scrolls sideways, so the ordinary wheel turns it too.
            if ui.rect_contains_pointer(ui.clip_rect()) {
                let wheel = ui.input_mut(|input| std::mem::take(&mut input.smooth_scroll_delta.y));
                if wheel != 0.0 {
                    ui.scroll_with_delta(vec2(wheel * 8.0, 0.0));
                }
            }
            filmstrip(ui, view, state, thumbnails);
        });
        ui.add_space(6.0);
        row + margins
    });
    // The narrowest window that keeps the controls row on one line.
    panel.inner
}

/// `[fps] | Frame X of Y | prev play next | Loop A–B [ ] All | [v] Previews`, with the
/// buttons in the middle. Returns the width the row needs to keep the buttons centred.
fn controls_row(ui: &mut egui::Ui, state: &mut ViewerState) -> f32 {
    let height = ui.spacing().interact_size.y.max(ICON_BUTTON.y * PLAY_SCALE);
    let spacing = ui.spacing().item_spacing.x;
    let buttons = (2.0 + PLAY_SCALE) * ICON_BUTTON.x + 2.0 * spacing;
    let side = ((ui.available_width() - buttons) / 2.0 - spacing).max(0.0);
    let digits = state.frame_count.to_string().len();
    ui.horizontal(|ui| {
        // Built from the middle outwards, so the left side runs right to left.
        let left = ui.allocate_ui_with_layout(
            vec2(side, height),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                ui.separator();
                steady_label(
                    ui,
                    format!("Frame {} of {}", state.frame, state.frame_count),
                    |digit| format!("Frame {} of {}", digit.repeat(digits), state.frame_count),
                );
                ui.separator();
                ui.add(egui::Slider::new(&mut state.fps, 1.0..=60.0).suffix(" fps"));
                ui.min_rect().width()
            },
        );

        if icon_button(ui, Icon::Previous, 1.0, "Previous frame (←)") {
            state.step(-1);
        }
        let (icon, hint) = if state.playing {
            (Icon::Pause, "Pause (Space)")
        } else {
            (Icon::Play, "Play (Space)")
        };
        if icon_button(ui, icon, PLAY_SCALE, hint) {
            state.toggle_playing();
        }
        if icon_button(ui, Icon::Next, 1.0, "Next frame (→)") {
            state.step(1);
        }

        let right = ui.horizontal(|ui| {
            ui.separator();
            steady_label(
                ui,
                format!("Loop {}–{}", state.range.0, state.range.1),
                |digit| format!("Loop {0}–{0}", digit.repeat(digits)),
            );
            if ui
                .button("[")
                .on_hover_text("Start the loop here ([)")
                .clicked()
            {
                state.set_loop_start();
            }
            if ui
                .button("]")
                .on_hover_text("End the loop here (])")
                .clicked()
            {
                state.set_loop_end();
            }
            if ui
                .button("All")
                .on_hover_text("Loop over every frame")
                .clicked()
            {
                state.reset_loop();
            }
            ui.separator();
            ui.checkbox(&mut state.previews, "Previews")
                .on_hover_text("Show every frame as a large preview");
        });
        // The buttons in the middle with the wider side's room on both sides.
        let sides = left.inner.max(right.response.rect.width());
        buttons + 2.0 * (sides + spacing)
    })
    .inner
}

/// A label as wide as `widest` makes it with any one digit repeated, so changing
/// numbers do not push its neighbours around.
fn steady_label(ui: &mut egui::Ui, text: String, widest: impl Fn(&str) -> String) {
    let width = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"]
        .into_iter()
        .map(|digit| {
            egui::WidgetText::from(widest(digit))
                .into_galley(
                    ui,
                    Some(egui::TextWrapMode::Extend),
                    f32::INFINITY,
                    egui::TextStyle::Body,
                )
                .size()
                .x
        })
        .fold(0.0, f32::max);
    ui.add_sized(
        vec2(width, ui.spacing().interact_size.y),
        egui::Label::new(text),
    );
}

#[derive(Clone, Copy)]
enum Icon {
    Previous,
    Play,
    Pause,
    Next,
}

/// A button with a drawn icon: the UI font has no media symbols.
/// The button and its icon are `scale` times the size of an ordinary [`ICON_BUTTON`].
fn icon_button(ui: &mut egui::Ui, icon: Icon, scale: f32, hint: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(ICON_BUTTON * scale, Sense::click());
    let style = ui.style().interact(&response);
    let painter = ui.painter();
    painter.rect(
        rect,
        style.corner_radius,
        style.bg_fill,
        style.bg_stroke,
        StrokeKind::Inside,
    );
    let color = style.fg_stroke.color;
    let c = rect.center();
    let s = scale;
    let triangle = |tip_x: f32, base_x: f32| {
        egui::Shape::convex_polygon(
            vec![
                pos2(base_x, c.y - 5.0 * s),
                pos2(tip_x, c.y),
                pos2(base_x, c.y + 5.0 * s),
            ],
            color,
            Stroke::NONE,
        )
    };
    let bar = |x: f32| Rect::from_center_size(pos2(x, c.y), vec2(2.0 * s, 10.0 * s));
    match icon {
        Icon::Play => {
            painter.add(triangle(c.x + 5.0 * s, c.x - 4.0 * s));
        }
        Icon::Pause => {
            painter.rect_filled(bar(c.x - 3.0 * s), 0.0, color);
            painter.rect_filled(bar(c.x + 3.0 * s), 0.0, color);
        }
        Icon::Previous => {
            painter.rect_filled(bar(c.x - 5.0 * s), 0.0, color);
            painter.add(triangle(c.x - 3.0 * s, c.x + 5.0 * s));
        }
        Icon::Next => {
            painter.rect_filled(bar(c.x + 5.0 * s), 0.0, color);
            painter.add(triangle(c.x + 3.0 * s, c.x - 5.0 * s));
        }
    }
    response.on_hover_text(hint).clicked()
}

fn filmstrip(ui: &mut egui::Ui, view: &View, state: &mut ViewerState, thumbnails: &mut Thumbnails) {
    let size = [view.file.width, view.file.height];
    let load = |ui: &egui::Ui, name: String, frame: usize| {
        let canvas = view.file.canvas(frame)?;
        let image = canvas_image(&canvas, size, view.palette);
        Some(
            ui.ctx()
                .load_texture(name, image, egui::TextureOptions::NEAREST),
        )
    };
    let changed = thumbnails
        .current
        .as_ref()
        .is_none_or(|t| t.frame != state.frame);
    if changed && let Some(texture) = load(ui, "current frame".to_string(), state.frame) {
        thumbnails.current = Some(Thumbnail {
            frame: state.frame,
            texture,
        });
    }
    let previews = state.previews;
    if previews && thumbnails.all.is_none() {
        let all = view.file.frames.iter().enumerate().map(|(index, frame)| {
            let drawn = !frame.pixels.is_empty();
            drawn
                .then(|| load(ui, format!("frame {index}"), index))
                .flatten()
        });
        thumbnails.all = Some(all.collect());
    }
    let current_frame = state.frame;
    let current_texture = thumbnails.current.as_ref().map(|t| &t.texture);
    let texture = |index: usize| {
        if index == current_frame {
            current_texture
        } else {
            thumbnails
                .all
                .as_ref()
                .and_then(|all| all.get(index)?.as_ref())
        }
    };

    let visuals = ui.visuals().clone();
    let accent = visuals.selection.bg_fill;
    let strip_height = CURRENT_CARD.y + 2.0 * LOOP_PAD;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = CARD_GAP;
        // Room for the loop background to reach past the first card.
        ui.add_space(CARD_GAP / 2.0);
        // The loop background goes under the cards, so its place is reserved first.
        let loop_background = ui.painter().add(egui::Shape::Noop);
        let pointer = ui.input(|input| input.pointer.hover_pos());
        // Scrolling under a held button would move the strip while it is being scrubbed.
        let follow = changed && !ui.input(|input| input.pointer.primary_down());
        let mut slots = Vec::with_capacity(view.file.frames.len());
        for (index, frame) in view.file.frames.iter().enumerate() {
            let current = index == state.frame;
            let card = if current || previews {
                CURRENT_CARD
            } else {
                OTHER_CARD
            };
            let (slot, _) = ui.allocate_exact_size(vec2(card.x, strip_height), Sense::hover());
            slots.push(slot);
            let rect = Rect::from_center_size(slot.center(), card);
            let painter = ui.painter();
            let empty = frame.pixels.is_empty();
            let hovered = pointer.is_some_and(|at| slot.contains(at));
            if current {
                draw_card(
                    painter,
                    &visuals,
                    rect,
                    texture(index),
                    size,
                    Stroke::new(2.0, accent),
                );
            } else if previews {
                let widget = if hovered {
                    &visuals.widgets.hovered
                } else {
                    &visuals.widgets.inactive
                };
                draw_card(
                    painter,
                    &visuals,
                    rect,
                    texture(index),
                    size,
                    widget.bg_stroke,
                );
            } else if empty {
                painter.rect_stroke(
                    rect,
                    2.0,
                    visuals.widgets.inactive.bg_stroke,
                    StrokeKind::Inside,
                );
            } else {
                let fill = if hovered {
                    visuals.widgets.hovered.bg_fill
                } else {
                    visuals.widgets.inactive.bg_fill
                };
                painter.rect_filled(rect, 2.0, fill);
            }
            if current && follow {
                ui.scroll_to_rect(slot, None);
            }
        }
        if slots.is_empty() {
            return;
        }
        if let (Some(first), Some(last)) = (slots.get(state.range.0), slots.get(state.range.1)) {
            let band = Rect::from_min_max(first.min, last.max).expand2(vec2(CARD_GAP / 2.0, 0.0));
            ui.painter().set(
                loop_background,
                egui::Shape::rect_filled(band, 4.0, accent.gamma_multiply(0.35)),
            );
        }

        // One interaction for the whole strip: a press picks the frame under the pointer,
        // and dragging with the button held keeps picking until it is released.
        let strip = slots
            .iter()
            .fold(Rect::NOTHING, |all, slot| all.union(*slot));
        let response = ui.interact(
            strip,
            ui.scope_id().with("filmstrip"),
            Sense::click_and_drag(),
        );
        if response.is_pointer_button_down_on()
            && let Some(at) = response.interact_pointer_pos()
        {
            state.set_frame(slot_at(&slots, at.x));
        }
        if let Some(at) = response.hover_pos() {
            let index = slot_at(&slots, at.x);
            let empty = view.file.frames[index].pixels.is_empty();
            let hint = if empty {
                format!("Frame {index}, empty")
            } else {
                format!("Frame {index}")
            };
            response.on_hover_text_at_pointer(hint);
        }
    });
}

/// The slot nearest to `x`; past either end of the strip, the first or last one.
pub fn slot_at(slots: &[Rect], x: f32) -> usize {
    slots
        .iter()
        .position(|slot| x < slot.right() + CARD_GAP / 2.0)
        .unwrap_or(slots.len().saturating_sub(1))
}
