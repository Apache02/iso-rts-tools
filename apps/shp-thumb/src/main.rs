//! Thumbnailer for SHP sprites: draws the first frame with pixels into a PNG, for file
//! managers that follow the freedesktop thumbnailer specification, such as Nemo.

use clap::Parser;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use thumbnail::Image;

/// Writes a PNG thumbnail of the first frame of a SHP sprite.
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// SHP sprite file.
    input: PathBuf,
    /// PNG file to write.
    output: PathBuf,
    /// Longest side of the thumbnail in pixels.
    #[arg(default_value_t = 128, value_parser = clap::value_parser!(u32).range(1..=4096))]
    size: u32,
    /// Palette: a binary .pal of 768 bytes, or text with 256 lines of #rrggbb.
    /// Without it, the palette built into the program is used.
    #[arg(long)]
    palette: Option<PathBuf>,
}

/// The first frame with a pixel to show; empty and fully transparent frames are skipped.
fn first_drawn(file: &shp::Shp) -> Option<&shp::Frame> {
    file.frames
        .iter()
        .find(|frame| frame.pixels.iter().any(|&index| index != 0))
}

/// The frame in colour, at its own size; index 0 is transparent.
fn frame_image(frame: &shp::Frame, palette: &palette::Palette) -> Image {
    let rgba = frame
        .pixels
        .iter()
        .flat_map(|&index| {
            let [r, g, b] = palette[usize::from(index)];
            [r, g, b, if index == 0 { 0 } else { 255 }]
        })
        .collect();
    Image {
        width: u32::from(frame.width),
        height: u32::from(frame.height),
        rgba,
    }
}

/// The given palette, or the built-in one.
fn load_palette(path: Option<&Path>) -> Result<palette::Palette, String> {
    path.map_or(Ok(thumbnail::BUILTIN_PALETTE), thumbnail::load_palette)
}

fn run(cli: Cli) -> Result<(), String> {
    let bytes = std::fs::read(&cli.input)
        .map_err(|error| format!("failed to read {}: {error}", cli.input.display()))?;
    let file = shp::parse(&bytes).map_err(|error| format!("{}: {error}", cli.input.display()))?;
    let frame = first_drawn(&file)
        .ok_or_else(|| format!("{}: no frame has pixels to show", cli.input.display()))?;
    let palette = load_palette(cli.palette.as_deref())?;
    thumbnail::write_png(&cli.output, &frame_image(frame, &palette).fit(cli.size))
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
    use shp::test_util::{TestFrame, build_shp, rle_frame};

    fn grey() -> palette::Palette {
        std::array::from_fn(|index| [index as u8; 3])
    }

    fn frame(width: u16, height: u16, pixels: Vec<u8>) -> shp::Frame {
        shp::Frame {
            x: 0,
            y: 0,
            width,
            height,
            flags: 3,
            radar_color: [0; 3],
            pixels,
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("shp-thumb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn a_given_palette_wins_over_the_built_in_one() {
        let path = scratch("full.txt");
        std::fs::write(&path, "#102030\n".repeat(256)).unwrap();
        assert_eq!(load_palette(Some(&path)).unwrap()[0], [0x10, 0x20, 0x30]);
    }

    #[test]
    fn without_a_palette_the_built_in_one_is_used() {
        assert_eq!(load_palette(None).unwrap(), thumbnail::BUILTIN_PALETTE);
    }

    #[test]
    fn index_zero_is_transparent() {
        let image = frame_image(&frame(2, 1, vec![0, 9]), &grey());
        assert_eq!(image.rgba, [0, 0, 0, 0, 9, 9, 9, 255]);
    }

    #[test]
    fn empty_and_transparent_frames_are_skipped() {
        let bytes = build_shp(
            [2, 1],
            &[
                TestFrame {
                    rect: [0, 0, 2, 1],
                    flags: 3,
                    data: None,
                },
                TestFrame {
                    rect: [0, 0, 2, 1],
                    flags: 3,
                    data: Some(rle_frame(&[0, 0], 2)),
                },
                TestFrame {
                    rect: [0, 0, 2, 1],
                    flags: 3,
                    data: Some(rle_frame(&[0, 7], 2)),
                },
            ],
        );
        let file = shp::parse(&bytes).unwrap();
        assert_eq!(first_drawn(&file).unwrap().pixels, [0, 7]);
    }

    #[test]
    fn writes_a_png() {
        let input = scratch("a.shp");
        let bytes = build_shp(
            [2, 2],
            &[TestFrame {
                rect: [0, 0, 2, 2],
                flags: 3,
                data: Some(rle_frame(&[1, 2, 3, 0], 2)),
            }],
        );
        std::fs::write(&input, bytes).unwrap();
        let output = scratch("a.png");
        let cli = Cli::try_parse_from([
            "shp-thumb",
            input.to_str().unwrap(),
            output.to_str().unwrap(),
            "8",
        ])
        .unwrap();
        run(cli).unwrap();
        let written = std::fs::read(&output).unwrap();
        assert_eq!(&written[..8], b"\x89PNG\r\n\x1a\n");
    }

    #[test]
    fn a_file_that_is_not_shp_is_an_error() {
        let input = scratch("shape.shp");
        std::fs::write(&input, [0, 0, 0x27, 0x0a, 0, 0, 0, 0]).unwrap();
        let cli = Cli::try_parse_from(["shp-thumb", input.to_str().unwrap(), "out.png"]).unwrap();
        assert!(run(cli).is_err());
    }

    #[test]
    fn size_defaults_to_128() {
        let cli = Cli::try_parse_from(["shp-thumb", "a.shp", "a.png"]).unwrap();
        assert_eq!(cli.size, 128);
        assert!(Cli::try_parse_from(["shp-thumb", "a.shp", "a.png", "0"]).is_err());
    }
}
