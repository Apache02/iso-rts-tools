//! Small RGBA images for file manager thumbnails: fitting to a size and writing PNG,
//! and the palette built into the thumbnailers.

use std::path::Path;

pub use palette::BUILTIN as BUILTIN_PALETTE;

fn read(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|error| format!("failed to read {}: {error}", path.display()))
}

/// A palette file, binary `.pal` or text.
pub fn load_palette(path: &Path) -> Result<palette::Palette, String> {
    palette::parse_any(&read(path)?).map_err(|error| format!("{}: {error}", path.display()))
}

/// An RGBA image, row by row.
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Image {
    /// The image scaled with nearest neighbour, so pixel art stays sharp, until its
    /// longest side is `size`; neither side drops below one pixel.
    pub fn fit(&self, size: u32) -> Image {
        let longest = u64::from(self.width.max(self.height).max(1));
        let scaled = |side: u32| ((u64::from(side) * u64::from(size)) / longest).max(1) as u32;
        let (width, height) = (scaled(self.width), scaled(self.height));
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            let source_y = (u64::from(y) * u64::from(self.height) / u64::from(height)) as usize;
            for x in 0..width {
                let source_x = (u64::from(x) * u64::from(self.width) / u64::from(width)) as usize;
                let at = (source_y * self.width as usize + source_x) * 4;
                rgba.extend_from_slice(&self.rgba[at..at + 4]);
            }
        }
        Image {
            width,
            height,
            rgba,
        }
    }
}

pub fn write_png(path: &Path, image: &Image) -> Result<(), String> {
    let failed =
        |error: &dyn std::fmt::Display| format!("failed to write {}: {error}", path.display());
    let file = std::fs::File::create(path).map_err(|error| failed(&error))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), image.width, image.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|error| failed(&error))?;
    writer
        .write_image_data(&image.rgba)
        .map_err(|error| failed(&error))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A one-row image whose pixels have red values 1, 2, …
    fn row(width: u32) -> Image {
        Image {
            width,
            height: 1,
            rgba: (1..=width as u8).flat_map(|red| [red, 0, 0, 255]).collect(),
        }
    }

    fn reds(image: &Image) -> Vec<u8> {
        image.rgba.chunks(4).map(|pixel| pixel[0]).collect()
    }

    #[test]
    fn longest_side_becomes_the_size() {
        let image = Image {
            width: 4,
            height: 2,
            rgba: vec![9; 4 * 2 * 4],
        };
        let fitted = image.fit(128);
        assert_eq!((fitted.width, fitted.height), (128, 64));
        assert_eq!(fitted.rgba.len(), 128 * 64 * 4);
    }

    #[test]
    fn growing_keeps_pixels_sharp() {
        let fitted = row(2).fit(4);
        assert_eq!((fitted.width, fitted.height), (4, 2));
        assert_eq!(reds(&fitted), [1, 1, 2, 2, 1, 1, 2, 2]);
    }

    #[test]
    fn shrinking_picks_pixels() {
        assert_eq!(reds(&row(4).fit(2)), [1, 3]);
    }

    #[test]
    fn a_thin_image_keeps_at_least_one_pixel() {
        let fitted = row(200).fit(16);
        assert_eq!((fitted.width, fitted.height), (16, 1));
    }

    #[test]
    fn writes_a_png() {
        let path = std::env::temp_dir().join(format!("thumbnail-{}.png", std::process::id()));
        write_png(&path, &row(3)).unwrap();
        assert_eq!(&std::fs::read(&path).unwrap()[..8], b"\x89PNG\r\n\x1a\n");
    }
}
