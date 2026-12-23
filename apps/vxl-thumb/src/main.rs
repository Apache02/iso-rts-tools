//! Thumbnailer for VXL models: draws the model from the game camera into a PNG, for file
//! managers that follow the freedesktop thumbnailer specification, such as Nemo.

use clap::Parser;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use thumbnail::Image;
use voxel_bake::{FACINGS, GAME_PITCH, GAME_YAW, View};

/// Light from behind the camera's left and 45° up, as `vxl-view` starts with.
const LIGHT: [f32; 3] = [
    -std::f32::consts::FRAC_1_SQRT_2,
    0.0,
    std::f32::consts::FRAC_1_SQRT_2,
];
/// The largest voxel the model is baked at before fitting; enough for any thumbnail.
const MAX_PIXELS_PER_VOXEL: u32 = 16;

/// Writes a PNG thumbnail of a VXL model seen from the game camera.
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// VXL model file.
    input: PathBuf,
    /// PNG file to write.
    output: PathBuf,
    /// Longest side of the thumbnail in pixels.
    #[arg(default_value_t = 128, value_parser = clap::value_parser!(u32).range(1..=4096))]
    size: u32,
    /// Palette: a binary .pal of 768 bytes, or text with 256 lines of #rrggbb.
    /// Without it, the model's own palette is used, or the one built into the program
    /// when the model has none.
    #[arg(long)]
    palette: Option<PathBuf>,
    /// Direction the model faces, 0 to 31 clockwise from up. The default, 20, turns it
    /// 135° counter-clockwise from up, toward the lower left.
    #[arg(long, default_value_t = 20,value_parser = clap::value_parser!(u8).range(0..FACINGS as i64))]
    facing: u8,
}

/// The given palette, else the model's own, else the built-in one.
fn choose_palette(model: &vxl::Model, given: Option<&Path>) -> Result<palette::Palette, String> {
    match given {
        Some(path) => thumbnail::load_palette(path),
        None if model.has_palette => Ok(model.palette),
        None => Ok(thumbnail::BUILTIN_PALETTE),
    }
}

/// How bright a pixel is under `LIGHT`, the way the renderer shades voxels.
fn brightness(normal: [u8; 3]) -> f32 {
    let n = normal.map(|v| f32::from(v) / 127.5 - 1.0);
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2])
        .sqrt()
        .max(f32::EPSILON);
    let facing_light = (n[0] * LIGHT[0] + n[1] * LIGHT[1] + n[2] * LIGHT[2]) / length;
    (0.45 + 0.75 * facing_light.max(0.0)).min(1.0)
}

/// The baked frame in colour; index 0 is transparent.
fn shade(frame: &voxel_bake::Frame, palette: &palette::Palette) -> Image {
    let rgba = frame
        .color
        .iter()
        .zip(&frame.normal)
        .flat_map(|(&index, &normal)| {
            if index == 0 {
                return [0; 4];
            }
            let lit = brightness(normal);
            let [r, g, b] = palette[usize::from(index)].map(|v| (f32::from(v) * lit).round() as u8);
            [r, g, b, 255]
        })
        .collect();
    Image {
        width: frame.width,
        height: frame.height,
        rgba,
    }
}

/// The model from the game camera, its longest side `size`; `None` when it has no voxels.
fn render(model: &vxl::Model, palette: &palette::Palette, size: u32, facing: u8) -> Option<Image> {
    let prepared = voxel_bake::prepare(model);
    let visible = vec![true; model.sections.len()];
    let view = |pixels_per_voxel| View {
        yaw: GAME_YAW,
        pitch: GAME_PITCH,
        facing,
        pixels_per_voxel,
        ramp: 0,
    };
    // Baking at one pixel per voxel first gives the size to bake at for a sharp result.
    let probe = voxel_bake::bake(&prepared, &visible, view(1));
    let longest = probe.width.max(probe.height);
    if longest == 0 {
        return None;
    }
    let pixels_per_voxel = (size / longest).clamp(1, MAX_PIXELS_PER_VOXEL);
    let frame = voxel_bake::bake(&prepared, &visible, view(pixels_per_voxel));
    Some(shade(&frame, palette).fit(size))
}

fn run(cli: Cli) -> Result<(), String> {
    let bytes = std::fs::read(&cli.input)
        .map_err(|error| format!("failed to read {}: {error}", cli.input.display()))?;
    let model = vxl::parse(&bytes).map_err(|error| format!("{}: {error}", cli.input.display()))?;
    let palette = choose_palette(&model, cli.palette.as_deref())?;
    let image = render(&model, &palette, cli.size, cli.facing)
        .ok_or_else(|| format!("{}: the model has no voxels to show", cli.input.display()))?;
    thumbnail::write_png(&cli.output, &image)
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
    use super::*;
    use vxl::test_util::{PALETTE_OFFSET, build_vxl};

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vxl-thumb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    /// Two voxels of colour 5 with a gap between them, so the picture has empty pixels;
    /// the embedded palette is filled in when asked.
    fn block(with_palette: bool) -> Vec<u8> {
        let column = |index| (index, vec![(0, vec![(5, 0)])]);
        let mut bytes = build_vxl([5, 1, 1], &[column(0), column(4)]);
        if with_palette {
            for (index, chunk) in bytes[PALETTE_OFFSET..PALETTE_OFFSET + 768]
                .chunks_mut(3)
                .enumerate()
            {
                chunk.copy_from_slice(&[index as u8, 100, 200]);
            }
        }
        bytes
    }

    #[test]
    fn the_models_own_palette_is_used() {
        let model = vxl::parse(&block(true)).unwrap();
        assert_eq!(choose_palette(&model, None).unwrap()[5], [5, 100, 200]);
    }

    #[test]
    fn a_model_without_a_palette_uses_the_built_in_one() {
        let model = vxl::parse(&block(false)).unwrap();
        assert_eq!(
            choose_palette(&model, None).unwrap(),
            thumbnail::BUILTIN_PALETTE
        );
    }

    #[test]
    fn a_given_palette_wins_over_the_models() {
        let path = scratch("full.txt");
        std::fs::write(&path, "#102030\n".repeat(256)).unwrap();
        let model = vxl::parse(&block(true)).unwrap();
        assert_eq!(
            choose_palette(&model, Some(&path)).unwrap()[5],
            [0x10, 0x20, 0x30]
        );
    }

    #[test]
    fn light_from_the_side_dims_and_full_light_does_not() {
        assert_eq!(brightness([255, 128, 128]), 0.45);
        let toward_light = [
            ((LIGHT[0] + 1.0) * 127.5) as u8,
            128,
            ((LIGHT[2] + 1.0) * 127.5) as u8,
        ];
        assert!((brightness(toward_light) - 1.0).abs() < 1e-3);
    }

    #[test]
    fn renders_at_the_size_with_a_transparent_background() {
        let model = vxl::parse(&block(true)).unwrap();
        let palette = choose_palette(&model, None).unwrap();
        let image = render(&model, &palette, 64, 0).unwrap();
        assert_eq!(image.width.max(image.height), 64);
        let alphas: Vec<u8> = image.rgba.chunks(4).map(|pixel| pixel[3]).collect();
        assert!(alphas.contains(&0) && alphas.contains(&255));
    }

    #[test]
    fn an_empty_model_has_no_thumbnail() {
        let model = vxl::parse(&build_vxl([1, 1, 1], &[])).unwrap();
        assert_eq!(render(&model, &thumbnail::BUILTIN_PALETTE, 64, 0), None);
    }

    #[test]
    fn writes_a_png() {
        let input = scratch("a.vxl");
        std::fs::write(&input, block(true)).unwrap();
        let output = scratch("a.png");
        let cli = Cli::try_parse_from([
            "vxl-thumb",
            input.to_str().unwrap(),
            output.to_str().unwrap(),
            "32",
        ])
        .unwrap();
        run(cli).unwrap();
        assert_eq!(&std::fs::read(&output).unwrap()[..8], b"\x89PNG\r\n\x1a\n");
    }

    #[test]
    fn a_file_that_is_not_vxl_is_an_error() {
        let input = scratch("text.vxl");
        std::fs::write(&input, b"just some text").unwrap();
        let cli = Cli::try_parse_from(["vxl-thumb", input.to_str().unwrap(), "out.png"]).unwrap();
        assert!(run(cli).is_err());
    }

    #[test]
    fn options_default_and_range() {
        let cli = Cli::try_parse_from(["vxl-thumb", "a.vxl", "a.png"]).unwrap();
        assert_eq!((cli.size, cli.facing), (128, 20));
        assert!(Cli::try_parse_from(["vxl-thumb", "a.vxl", "a.png", "--facing", "32"]).is_err());
    }
}
