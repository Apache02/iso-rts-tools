use crate::load::Loaded;
use crate::state::ViewerState;

pub struct Controls {
    pub light_azimuth: f32,
    pub light_elevation: f32,
    pub team_enabled: bool,
    pub team: [u8; 3],
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            light_azimuth: 180.0,
            light_elevation: 45.0,
            team_enabled: false,
            team: [224, 64, 48],
        }
    }
}

impl Controls {
    pub fn light_dir(&self) -> [f32; 3] {
        let (azimuth, elevation) = (
            self.light_azimuth.to_radians(),
            self.light_elevation.to_radians(),
        );
        [
            elevation.cos() * azimuth.cos(),
            elevation.cos() * azimuth.sin(),
            elevation.sin(),
        ]
    }

    pub fn team_color(&self) -> Option<[u8; 3]> {
        self.team_enabled.then_some(self.team)
    }
}

pub fn show(
    ui: &mut egui::Ui,
    loaded: &Loaded,
    state: &mut ViewerState,
    controls: &mut Controls,
    bake_ms: f32,
) {
    egui::Panel::left("info")
        .default_size(260.0)
        .show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                sidebar(ui, loaded, state, controls, bake_ms);
            });
        });
}

fn sidebar(
    ui: &mut egui::Ui,
    loaded: &Loaded,
    state: &mut ViewerState,
    controls: &mut Controls,
    bake_ms: f32,
) {
    let model = &loaded.model;
    ui.heading("Model");
    ui.label(format!("Palette: {}", loaded.palette_name));
    let voxels: usize = model.sections.iter().map(|s| s.voxels.len()).sum();
    ui.label(format!("Sections: {}", model.sections.len()));
    ui.label(format!("Voxels: {voxels}"));
    ui.label(format!("Team colour: {}–{}", model.remap.0, model.remap.1));
    ui.label(format!("Facing: {}", state.view.facing));
    ui.label(format!("Zoom: {}×", state.view.pixels_per_voxel));
    ui.label(format!(
        "Camera: yaw {:.0}°, pitch {:.0}°",
        state.view.yaw.to_degrees(),
        state.view.pitch.to_degrees()
    ));
    ui.label(format!("Bake: {bake_ms:.2} ms"));

    ui.separator();
    ui.heading("Sections");
    for (index, section) in model.sections.iter().enumerate() {
        let mut on = state.visible[index];
        if ui.checkbox(&mut on, section.name.as_str()).changed() {
            state.set_section(index, on);
        }
        // Models can have many sections, so their numbers stay folded until asked for.
        egui::CollapsingHeader::new("Details")
            .id_salt(("section details", index))
            .default_open(false)
            .show(ui, |ui| {
                let [x, y, z] = section.size;
                ui.label(format!("Size: {x}×{y}×{z}"));
                ui.label(format!("Voxels: {}", section.voxels.len()));
                ui.label(format!("Scale: {:.5}", section.scale));
                ui.label(format!("Min: {:.2?}", section.bounds_min));
                ui.label(format!("Max: {:.2?}", section.bounds_max));
                ui.label(format!("Normals mode: {}", section.normals_mode));
            });
    }

    ui.separator();
    ui.heading("Light");
    ui.add(egui::Slider::new(&mut controls.light_azimuth, 0.0..=360.0).text("azimuth"));
    ui.add(egui::Slider::new(&mut controls.light_elevation, 5.0..=90.0).text("elevation"));

    ui.separator();
    ui.heading("Team colour");
    viewer::team_colour_row(ui, &mut controls.team_enabled, &mut controls.team);
}
