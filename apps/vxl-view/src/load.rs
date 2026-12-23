use std::path::Path;

pub struct Loaded {
    pub model: vxl::Model,
    pub palette: palette::Palette,
    pub palette_name: String,
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|error| format!("failed to read {}: {error}", path.display()))
}

/// The model, with the given palette (binary `.pal` or text), else the one it embeds,
/// else the built-in one when it embeds none.
pub fn load(vxl_path: &Path, palette_path: Option<&Path>) -> Result<Loaded, String> {
    let model =
        vxl::parse(&read(vxl_path)?).map_err(|error| format!("{}: {error}", vxl_path.display()))?;
    let Some(path) = palette_path else {
        if !model.has_palette {
            return Ok(Loaded {
                model,
                palette: palette::BUILTIN,
                palette_name: "built-in".to_string(),
            });
        }
        return Ok(Loaded {
            palette: model.palette,
            model,
            palette_name: "embedded".to_string(),
        });
    };
    let palette =
        palette::parse_any(&read(path)?).map_err(|error| format!("{}: {error}", path.display()))?;
    let palette_name = path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    Ok(Loaded {
        model,
        palette,
        palette_name,
    })
}
