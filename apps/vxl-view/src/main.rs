mod app;
mod load;
mod panel;
mod state;

use clap::Parser;
use std::path::PathBuf;
use std::process::ExitCode;

/// Shows a unit from a VXL file the way the game shows it.
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// VXL model file. Without one the window waits for a file to be dropped on it.
    vxl: Option<PathBuf>,
    /// Palette: a binary .pal of 768 bytes, or text with 256 lines of #rrggbb.
    /// Without it, the palette embedded in the VXL is used, or the built-in one when
    /// the VXL embeds none.
    #[arg(long)]
    palette: Option<PathBuf>,
    /// Grid cell size in voxels.
    #[arg(long, default_value_t = 40, value_parser = clap::value_parser!(u32).range(1..))]
    cell_size: u32,
}

fn run(cli: Cli) -> Result<(), String> {
    let file = match cli.vxl {
        Some(path) => Some((load::load(&path, cli.palette.as_deref())?, path)),
        None => None,
    };
    app::run(file, cli.palette, cli.cell_size)
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::load::load;
    use crate::state::ViewerState;
    use clap::Parser;
    use std::path::Path;
    use voxel_bake::{GAME_PITCH, GAME_YAW};
    use vxl::test_util::{PALETTE_OFFSET, build_vxl};

    fn scratch(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("vxl-view-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn vxl_bytes() -> Vec<u8> {
        build_vxl([1, 1, 1], &[(0, vec![(0, vec![(5, 0)])])])
    }

    #[test]
    fn dragging_right_decreases_yaw() {
        let mut state = ViewerState::new(1);
        state.orbit(10.0, 0.0);
        assert!(state.view.yaw < GAME_YAW);
    }

    #[test]
    fn default_light_comes_from_minus_x_and_above() {
        let [x, y, z] = crate::panel::Controls::default().light_dir();
        let half = std::f32::consts::FRAC_1_SQRT_2;
        assert!((x + half).abs() < 1e-4 && y.abs() < 1e-4 && (z - half).abs() < 1e-4);
    }

    #[test]
    fn team_color_is_off_by_default() {
        assert_eq!(crate::panel::Controls::default().team_color(), None);
    }

    #[test]
    fn cli_defaults() {
        let cli = crate::Cli::try_parse_from(["vxl-view", "a.vxl"]).unwrap();
        assert_eq!(cli.vxl.as_deref(), Some(Path::new("a.vxl")));
        assert_eq!(cli.palette, None);
        assert_eq!(cli.cell_size, 40);
        let bare = crate::Cli::try_parse_from(["vxl-view"]).unwrap();
        assert_eq!(bare.vxl, None);
    }

    #[test]
    fn cli_rejects_zero_cell_size() {
        assert!(crate::Cli::try_parse_from(["vxl-view", "a.vxl", "--cell-size", "0"]).is_err());
    }

    #[test]
    fn facing_wraps() {
        let mut state = ViewerState::new(1);
        state.rotate_facing(-1);
        assert_eq!(state.view.facing, 31);
        state.rotate_facing(1);
        assert_eq!(state.view.facing, 0);
    }

    #[test]
    fn pitch_is_clamped() {
        let mut state = ViewerState::new(1);
        state.orbit(0.0, 100000.0);
        assert!(state.view.pitch <= 85f32.to_radians() + 1e-4);
        state.orbit(0.0, -100000.0);
        assert!(state.view.pitch >= 5f32.to_radians() - 1e-4);
    }

    #[test]
    fn zoom_is_clamped() {
        let mut state = ViewerState::new(1);
        state.zoom(100);
        assert_eq!(state.view.pixels_per_voxel, 8);
        state.zoom(-100);
        assert_eq!(state.view.pixels_per_voxel, 1);
    }

    #[test]
    fn starts_in_game_view_at_zoom_3() {
        let state = ViewerState::new(2);
        assert_eq!((state.view.yaw, state.view.pitch), (GAME_YAW, GAME_PITCH));
        assert_eq!(state.view.pixels_per_voxel, 3);
        assert_eq!(state.visible, vec![true, true]);
        assert!(state.dirty);
    }

    #[test]
    fn reset_restores_game_view() {
        let mut state = ViewerState::new(1);
        state.rotate_facing(3);
        state.orbit(50.0, 30.0);
        state.reset_view();
        assert_eq!((state.view.yaw, state.view.pitch), (GAME_YAW, GAME_PITCH));
        assert_eq!(state.view.facing, 3);
    }

    #[test]
    fn changes_mark_dirty() {
        let mut state = ViewerState::new(1);
        state.dirty = false;
        state.rotate_facing(1);
        assert!(state.dirty);
        state.dirty = false;
        state.orbit(1.0, 1.0);
        assert!(state.dirty);
        state.dirty = false;
        state.zoom(1);
        assert!(state.dirty);
        state.dirty = false;
        state.set_section(0, false);
        assert!(state.dirty);
        assert_eq!(state.visible, vec![false]);
    }

    #[test]
    fn pan_does_not_mark_dirty() {
        let mut state = ViewerState::new(1);
        state.dirty = false;
        state.pan_by(5.0, -2.0);
        assert!(!state.dirty);
        assert_eq!(state.pan, [5.0, -2.0]);
    }

    #[test]
    fn out_of_range_section_is_ignored() {
        let mut state = ViewerState::new(1);
        state.set_section(9, false);
        assert_eq!(state.visible, vec![true]);
    }

    #[test]
    fn missing_file_reports_path() {
        let error = load(Path::new("/nonexistent.vxl"), None).err().unwrap();
        assert!(error.contains("/nonexistent.vxl"));
    }

    #[test]
    fn directory_is_an_error() {
        assert!(load(&std::env::temp_dir(), None).is_err());
    }

    #[test]
    fn not_a_vxl_is_an_error() {
        let path = scratch("text.vxl", b"just some text");
        assert!(load(&path, None).err().unwrap().contains("text.vxl"));
    }

    #[test]
    fn embedded_palette_used_by_default() {
        let mut bytes = vxl_bytes();
        let embedded = &mut bytes[PALETTE_OFFSET..PALETTE_OFFSET + palette::PAL_SIZE];
        for (index, colour) in embedded.chunks_mut(3).enumerate() {
            colour.copy_from_slice(&[index as u8, 100, 200]);
        }
        let path = scratch("a.vxl", &bytes);
        let loaded = load(&path, None).unwrap();
        assert_eq!(loaded.model.sections.len(), 1);
        assert_eq!(loaded.palette[5], [5, 100, 200]);
        assert_eq!(loaded.palette_name, "embedded");
    }

    #[test]
    fn built_in_palette_when_the_model_has_none() {
        let path = scratch("plain.vxl", &vxl_bytes());
        let loaded = load(&path, None).unwrap();
        assert_eq!(loaded.palette, palette::BUILTIN);
        assert_eq!(loaded.palette_name, "built-in");
    }

    #[test]
    fn text_palette_replaces_embedded() {
        let model = scratch("b.vxl", &vxl_bytes());
        let palette = scratch("full.txt", "#102030\n".repeat(256).as_bytes());
        let loaded = load(&model, Some(&palette)).unwrap();
        assert_eq!(loaded.palette[0], [0x10, 0x20, 0x30]);
        assert_eq!(loaded.palette_name, "full.txt");
    }

    #[test]
    fn binary_palette_replaces_embedded() {
        let model = scratch("c.vxl", &vxl_bytes());
        let mut bytes = vec![0u8; palette::PAL_SIZE];
        bytes[..3].copy_from_slice(&[63, 32, 1]);
        let palette = scratch("unit.pal", &bytes);
        assert_eq!(
            load(&model, Some(&palette)).unwrap().palette[0],
            [255, 130, 4]
        );
    }

    #[test]
    fn bad_palette_is_an_error() {
        let model = scratch("d.vxl", &vxl_bytes());
        let palette = scratch("short.txt", b"#000\n#111\n#222\n");
        let error = load(&model, Some(&palette)).err().unwrap();
        assert!(error.contains("short.txt"));
    }
}
