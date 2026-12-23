use std::path::Path;

pub struct Loaded {
    pub file: shp::Shp,
    pub palette: palette::Palette,
    pub palette_name: String,
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|error| format!("failed to read {}: {error}", path.display()))
}

/// The sprite with the given palette, or with the built-in one.
pub fn open(shp_path: &Path, palette_path: Option<&Path>) -> Result<Loaded, String> {
    let palette_name = palette_path
        .and_then(Path::file_name)
        .map_or("built-in".to_string(), |name| {
            name.to_string_lossy().into_owned()
        });
    Ok(Loaded {
        file: load(shp_path)?,
        palette: load_palette(palette_path)?,
        palette_name,
    })
}

pub fn load(shp_path: &Path) -> Result<shp::Shp, String> {
    shp::parse(&read(shp_path)?).map_err(|error| format!("{}: {error}", shp_path.display()))
}

/// The given palette, binary `.pal` or text, or the built-in one when there is none.
pub fn load_palette(path: Option<&Path>) -> Result<palette::Palette, String> {
    let Some(path) = path else {
        return Ok(palette::BUILTIN);
    };
    palette::parse_any(&read(path)?).map_err(|error| format!("{}: {error}", path.display()))
}
