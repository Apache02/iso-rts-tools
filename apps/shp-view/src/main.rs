mod app;
mod load;
mod panel;
mod sprite;
mod state;

use clap::Parser;
use std::path::PathBuf;
use std::process::ExitCode;

/// Shows the frames of a SHP sprite on the game grid.
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// SHP sprite file. Without one the window waits for a file to be dropped on it.
    file: Option<PathBuf>,
    /// Palette: a binary .pal of 768 bytes, or text with 256 lines of #rrggbb.
    /// Without it, the built-in palette is used.
    #[arg(long)]
    palette: Option<PathBuf>,
    /// Grid cell side in pixels before projection; 42 gives the 60×30 game cell.
    #[arg(long, default_value_t = 42, value_parser = clap::value_parser!(u32).range(1..))]
    cell_size: u32,
}

fn run(cli: Cli) -> Result<(), String> {
    let file = match cli.file {
        Some(path) => Some((load::open(&path, cli.palette.as_deref())?, path)),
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
    use crate::load::{load, load_palette};
    use crate::state::ViewerState;
    use clap::Parser;
    use shp::test_util::{TestFrame, build_shp, rle_frame};
    use std::path::Path;

    fn scratch(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("shp-view-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn shp_bytes() -> Vec<u8> {
        build_shp(
            [2, 2],
            &[TestFrame {
                rect: [0, 0, 2, 2],
                flags: 3,
                data: Some(rle_frame(&[1, 0, 0, 2], 2)),
            }],
        )
    }

    fn playing(frames: usize) -> ViewerState {
        let mut state = ViewerState::new(frames);
        state.fps = 10.0;
        state.toggle_playing();
        state
    }

    #[test]
    fn cli_defaults() {
        let cli = crate::Cli::try_parse_from(["shp-view", "a.shp"]).unwrap();
        assert_eq!(cli.file.as_deref(), Some(Path::new("a.shp")));
        assert_eq!(cli.palette, None);
        assert_eq!(cli.cell_size, 42);
        let bare = crate::Cli::try_parse_from(["shp-view"]).unwrap();
        assert_eq!(bare.file, None);
    }

    #[test]
    fn cli_takes_a_palette() {
        let cli = crate::Cli::try_parse_from(["shp-view", "a.shp", "--palette", "p.txt"]).unwrap();
        assert_eq!(cli.palette.as_deref(), Some(Path::new("p.txt")));
    }

    #[test]
    fn loads_a_valid_sprite() {
        let path = scratch("a.shp", &shp_bytes());
        assert_eq!(load(&path).unwrap().frames.len(), 1);
    }

    #[test]
    fn not_a_shp_reports_path() {
        let path = scratch("text.shp", b"just some text");
        assert!(load(&path).err().unwrap().contains("text.shp"));
    }

    #[test]
    fn missing_palette_reports_path() {
        let error = load_palette(Some(Path::new("/nonexistent.txt")))
            .err()
            .unwrap();
        assert!(error.contains("/nonexistent.txt"));
    }

    #[test]
    fn loads_a_binary_palette() {
        let mut bytes = vec![0u8; palette::PAL_SIZE];
        bytes[3..6].copy_from_slice(&[63, 32, 1]);
        let path = scratch("unit.pal", &bytes);
        assert_eq!(load_palette(Some(&path)).unwrap()[1], [255, 130, 4]);
    }

    #[test]
    fn no_palette_is_the_built_in_one() {
        assert_eq!(load_palette(None).unwrap(), palette::BUILTIN);
    }

    #[test]
    fn sprite_is_scaled_and_centred() {
        let frame = crate::sprite::frame(&[1, 2, 3, 4], [2, 2], 2);
        assert_eq!((frame.width, frame.height, frame.origin), (4, 4, [2, 2]));
        assert_eq!(&frame.color[..8], &[1, 1, 2, 2, 1, 1, 2, 2]);
        assert_eq!(&frame.color[8..12], &[3, 3, 4, 4]);
        assert!(frame.depth.iter().all(|&d| d < 0.0));
    }

    #[test]
    fn step_stops_at_the_ends() {
        let mut state = ViewerState::new(3);
        state.step(-1);
        assert_eq!(state.frame, 0);
        state.step(5);
        assert_eq!(state.frame, 2);
        state.step(1);
        assert_eq!(state.frame, 2);
    }

    #[test]
    fn empty_sprite_does_not_step() {
        let mut state = ViewerState::new(0);
        state.step(1);
        state.advance(1.0);
        assert_eq!(state.frame, 0);
    }

    #[test]
    fn playback_loops_inside_the_range() {
        let mut state = playing(8);
        state.set_range(2, 4);
        let mut seen = Vec::new();
        for _ in 0..5 {
            state.advance(0.1);
            seen.push(state.frame);
        }
        assert_eq!(seen, [2, 3, 4, 2, 3]);
    }

    #[test]
    fn paused_playback_does_not_move() {
        let mut state = ViewerState::new(4);
        state.advance(10.0);
        assert_eq!(state.frame, 0);
    }

    #[test]
    fn range_is_clamped() {
        let mut state = ViewerState::new(4);
        state.set_range(3, 1);
        assert_eq!(state.range, (3, 3));
        state.set_range(9, 9);
        assert_eq!(state.range, (3, 3));
    }

    #[test]
    fn loop_bounds_follow_the_current_frame() {
        let mut state = ViewerState::new(10);
        state.set_frame(6);
        state.set_loop_start();
        assert_eq!(state.range, (6, 9));
        state.set_frame(3);
        state.set_loop_end();
        assert_eq!(state.range, (3, 3));
        state.set_frame(5);
        state.set_loop_end();
        assert_eq!(state.range, (3, 5));
        state.reset_loop();
        assert_eq!(state.range, (0, 9));
    }

    #[test]
    fn loop_start_past_the_end_moves_the_end() {
        let mut state = ViewerState::new(10);
        state.set_range(1, 4);
        state.set_frame(7);
        state.set_loop_start();
        assert_eq!(state.range, (7, 7));
    }

    #[test]
    fn thumbnail_fits_inside_the_card() {
        let card = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(60.0, 80.0));
        let wide = crate::panel::fit(card, [120, 60]);
        assert_eq!((wide.width(), wide.height()), (60.0, 30.0));
        assert_eq!(wide.center(), card.center());
        let tall = crate::panel::fit(card, [10, 40]);
        assert_eq!((tall.width(), tall.height()), (20.0, 80.0));
    }

    #[test]
    fn slot_under_the_pointer_clamps_to_the_strip() {
        let slot = |left: f32, width: f32| {
            egui::Rect::from_min_size(egui::pos2(left, 0.0), egui::vec2(width, 10.0))
        };
        let slots = [slot(0.0, 18.0), slot(22.0, 72.0), slot(98.0, 18.0)];
        let at = |x| crate::panel::slot_at(&slots, x);
        assert_eq!(
            [at(-50.0), at(5.0), at(19.0), at(21.0), at(90.0)],
            [0, 0, 0, 1, 1]
        );
        assert_eq!([at(100.0), at(500.0)], [2, 2]);
    }

    #[test]
    fn index_zero_is_transparent_in_the_thumbnail() {
        let palette: palette::Palette = std::array::from_fn(|index| [index as u8; 3]);
        let image = crate::panel::canvas_image(&[0, 9], [2, 1], &palette);
        assert_eq!(image.pixels[0].a(), 0);
        assert_eq!(image.pixels[1], egui::Color32::from_rgb(9, 9, 9));
    }

    #[test]
    fn zoom_is_clamped_and_marks_dirty() {
        let mut state = ViewerState::new(1);
        state.dirty = false;
        state.zoom(100);
        assert_eq!(state.zoom, 8);
        assert!(state.dirty);
        state.zoom(-100);
        assert_eq!(state.zoom, 1);
    }

    #[test]
    fn pan_does_not_mark_dirty() {
        let mut state = ViewerState::new(1);
        state.dirty = false;
        state.pan_by(5.0, -2.0);
        assert!(!state.dirty);
        state.reset_pan();
        assert_eq!(state.pan, [0.0, 0.0]);
    }
}
