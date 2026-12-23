//! Loading a map: its file, the art of its theater, and where each picture goes.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use game_files::{Files, Game, Places, Theater, TheaterKind, Types, locate, theater_kind};
use gfx::terrain::{CellLook, NO_TINT, TerrainCell};
use ini::Ini;
use mapfile::MapFile;
use mix::Archive;

use crate::minimap::Minimap;
use crate::objects::ObjectSprites;
use crate::tiles::TileLibrary;
use crate::units::UnitSprites;

/// Maps packed in an archive.
const PACKED_EXTENSIONS: [&str; 2] = ["mmx", "yro"];
/// The largest maps are a few megabytes; anything far larger is another kind of file.
const MAX_FILE_SIZE: u64 = 64 << 20;

/// What maps of one theater share.
pub struct Ground {
    pub theater: Theater,
    pub library: TileLibrary,
    pub files: Files,
}

/// A map with everything needed to draw it.
pub struct LoadedMap {
    /// `[Basic] Name=`, or the file's name.
    pub name: String,
    pub minimap: Minimap,
    pub map: MapFile,
    pub types: Types,
    pub ground: Arc<Ground>,
    pub cells: Vec<TerrainCell>,
    /// Terrain objects and overlays, and the frames of these and `units`.
    pub sprites: ObjectSprites,
    pub units: UnitSprites,
    /// Cells drawn in a plain colour, as their tile has no picture.
    pub missing_cells: usize,
    /// Those of them whose tile number is past the end of the installed catalogue.
    pub past_catalogue: usize,
    /// One line per thing that is not drawn or could not be read.
    pub problems: Vec<String>,
}

/// Loads maps one after another, keeping the open game and the last theater.
pub struct Loader {
    places: Places,
    game: Option<Game>,
    ground: Option<Arc<Ground>>,
}

impl Loader {
    pub fn new(places: Places) -> Loader {
        Loader {
            places,
            game: None,
            ground: None,
        }
    }

    /// Loads a map file. The error is a message for the user, naming the file at fault.
    pub fn load(&mut self, path: &Path) -> Result<LoadedMap, String> {
        let shown = path.display();
        let mut bytes = read(path).map_err(|e| format!("{shown}: {e}"))?;
        if is_packed(path) {
            bytes = unpacked(bytes).map_err(|e| format!("{shown}: {e}"))?;
        }
        let map = MapFile::parse(&bytes).map_err(|e| format!("{shown}: {e}"))?;
        let kind = theater_kind(&map.theater)
            .ok_or_else(|| format!("{shown}: there is no theater {:?}", map.theater))?;
        let ground = self.ground(kind)?;
        let ini = Ini::parse(&bytes);
        let types = Types::load(&ground.files, &ini).map_err(|e| e.to_string())?;

        // How many cells lack the picture of each tile number.
        let mut missing: BTreeMap<u16, usize> = BTreeMap::new();
        let cells = map
            .cells
            .iter()
            .map(|cell| {
                let look = ground
                    .library
                    .look(&ground.theater, cell)
                    .unwrap_or_else(|| {
                        *missing.entry(cell.tile).or_default() += 1;
                        CellLook::Colour(mapfile::cell_colour(Some(&ground.theater.sets), cell))
                    });
                TerrainCell {
                    x: cell.x.into(),
                    y: cell.y.into(),
                    level: cell.level.into(),
                    look,
                    tint: NO_TINT,
                }
            })
            .collect();

        let mut sprites = ObjectSprites::new(&map, &ground.files, &types);
        let (files, theater) = (&ground.files, &ground.theater);
        let units = UnitSprites::new(&map, files, theater, &types, &mut sprites.frames);
        let missing_cells = missing.values().sum();
        let mut past_catalogue = 0;
        let mut problems = map_problems(&map);
        for (tile, cells) in missing {
            let why = if usize::from(tile) >= ground.theater.tile_count() {
                past_catalogue += cells;
                ": past the end of the tile catalogue".to_string()
            } else if let Some(file) = ground.theater.catalogue_file(tile) {
                format!(" ({file}): no picture")
            } else {
                ": no picture".to_string()
            };
            problems.push(format!("tile {tile}{why}, cells: {cells}"));
        }
        problems.extend_from_slice(&ground.files.warnings);
        problems.extend_from_slice(&ground.theater.broken);
        problems.extend_from_slice(&sprites.problems);
        problems.extend_from_slice(&units.problems);
        Ok(LoadedMap {
            name: map_name(&ini, path),
            minimap: Minimap::new(&map, &ground.theater, &types),
            map,
            types,
            ground,
            cells,
            sprites,
            units,
            missing_cells,
            past_catalogue,
            problems,
        })
    }

    /// The art of a theater, read again only when it is not that of the last map. The game is
    /// looked for each time until it is found, so that mending the settings needs no restart.
    fn ground(&mut self, kind: &'static TheaterKind) -> Result<Arc<Ground>, String> {
        if let Some(ground) = &self.ground
            && ground.theater.kind == kind
        {
            return Ok(ground.clone());
        }
        let game = match self.game.take() {
            Some(game) => game,
            None => {
                let dir = locate(&self.places).map_err(|e| e.to_string())?;
                Game::open(&dir).map_err(|e| e.to_string())?
            }
        };
        let game = self.game.insert(game);
        let files = game.files(kind).map_err(|e| e.to_string())?;
        let theater = Theater::load(&files).map_err(|e| e.to_string())?;
        let library = TileLibrary::new(&theater);
        let ground = Arc::new(Ground {
            theater,
            library,
            files,
        });
        self.ground = Some(ground.clone());
        Ok(ground)
    }
}

fn is_packed(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        PACKED_EXTENSIONS
            .iter()
            .any(|packed| extension.eq_ignore_ascii_case(packed))
    })
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE_SIZE + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_FILE_SIZE {
        return Err("too large to be a map".to_string());
    }
    Ok(bytes)
}

/// The map in a packed one. The other file there lists it for the game's menu; as archives keep
/// no names, the map is known by its cells.
fn unpacked(bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    let archive = Archive::from_bytes(bytes).map_err(|e| e.to_string())?;
    for entry in archive
        .ids()
        .into_iter()
        .filter_map(|id| archive.read_id(id))
    {
        let entry = entry.map_err(|e| e.to_string())?;
        if Ini::parse(&entry).section("IsoMapPack5").is_some() {
            return Ok(entry);
        }
    }
    Err("the archive has no map in it".to_string())
}

fn map_name(ini: &Ini, path: &Path) -> String {
    ini.section("Basic")
        .and_then(|basic| basic.get("Name"))
        .filter(|name| !name.is_empty())
        .map_or_else(
            || {
                let stem: PathBuf = path.file_stem().unwrap_or_default().into();
                stem.display().to_string()
            },
            str::to_string,
        )
}

/// What the map file itself holds that is not drawn.
fn map_problems(map: &MapFile) -> Vec<String> {
    let mut problems: Vec<String> = map
        .overlay_error
        .iter()
        .map(|e| format!("overlays: {e}"))
        .collect();
    for (count, what) in [
        (map.skipped_waypoints, "waypoints"),
        (map.skipped_terrain, "terrain objects"),
        (map.skipped_overlays, "overlays"),
    ] {
        if count > 0 {
            problems.push(format!("{count} {what} are off the map"));
        }
    }
    for (count, section) in [
        (map.skipped_structures, "Structures"),
        (map.skipped_units, "Units"),
        (map.skipped_aircraft, "Aircraft"),
        (map.skipped_infantry, "Infantry"),
    ] {
        if count > 0 {
            problems.push(format!(
                "{count} lines of [{section}] are damaged or off the map"
            ));
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_game::{map_text, picture, write};
    use game_files::PaletteKind;
    use game_files::test_util::{Folder, text_file, tiles_ini};
    use gfx::sprites::PaletteId;
    use mix::test_util::{Form, build_mix};

    /// A game with a tree and ore, and a loader for it.
    fn game(name: &str) -> (Folder, Loader) {
        let pictures = vec![picture("tree05.tem", &[7, 8]), picture("ore.shp", &[5, 6])];
        let folder = write(&format!("load-{name}"), pictures);
        let loader = Loader::new(Places {
            flag: Some(folder.path().to_path_buf()),
            working_dir: folder.path().to_path_buf(),
            vera_dir: None,
        });
        (folder, loader)
    }

    fn save(folder: &Folder, name: &str, bytes: &[u8]) -> PathBuf {
        let path = folder.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn error(loader: &mut Loader, path: &Path) -> String {
        match loader.load(path) {
            Ok(map) => panic!("{} loaded", map.name),
            Err(message) => message,
        }
    }

    #[test]
    fn loads_a_map() {
        let (folder, mut loader) = game("whole");
        let text = map_text("TEMPERATE", "4003=TREE05", &[(4, 3, 0, 0)], &[]);
        let loaded = loader
            .load(&save(&folder, "a.map", text.as_bytes()))
            .unwrap();
        assert_eq!(loaded.name, "Test Hills");
        assert_eq!(loaded.cells.len(), loaded.map.cells.len());
        // Rows of 4 and 3 cells in turn, twice the height of them.
        assert_eq!(loaded.cells.len(), 21);
        assert!(
            loaded
                .cells
                .iter()
                .all(|cell| matches!(cell.look, CellLook::Tile { .. }))
        );
        assert_eq!((loaded.missing_cells, loaded.past_catalogue), (0, 0));
        assert!(loaded.problems.is_empty(), "{:?}", loaded.problems);
        for (sprites, palette) in [
            (&loaded.sprites.objects, PaletteKind::Tiles),
            (&loaded.sprites.overlays, PaletteKind::Objects),
        ] {
            assert_eq!(sprites.len(), 2, "a shadow and a body");
            assert!(
                sprites
                    .iter()
                    .all(|sprite| sprite.palette == palette as PaletteId)
            );
        }
    }

    #[test]
    fn units_come_with_the_map_and_their_problems() {
        let (folder, mut loader) = game("units");
        let text = map_text("TEMPERATE", "4003=TREE05", &[], &[])
            + "[Colors]\nBlue=170,255,255\n[Alex]\nColor=Blue\n[ORE]\n\
               [Structures]\n0=Alex,ORE,256,4,4,0\n1=Alex,ORE,256,1,1,0\n\
               [Units]\n0=Alex\n[Aircraft]\n0=Alex\n[Infantry]\n0=Alex,GONE,256,4,4,0,Guard,0\n\
               1=Alex\n2=Alex\n";
        let path = save(&folder, "a.map", text.as_bytes());
        let loaded = loader.load(&path).unwrap();
        let [_, body] = loaded.units.buildings[..] else {
            panic!("a shadow and a body");
        };
        // The frames of the tree come first in the same list.
        let frame = &loaded.sprites.frames[body.frame as usize];
        assert_eq!(frame.pixels, [5, 5]);
        assert_eq!(
            loaded.problems,
            [
                "1 lines of [Structures] are damaged or off the map",
                "1 lines of [Units] are damaged or off the map",
                "1 lines of [Aircraft] are damaged or off the map",
                "2 lines of [Infantry] are damaged or off the map",
                "GONE: not in the rules"
            ]
        );
    }

    #[test]
    fn a_map_without_a_name_has_that_of_its_file() {
        let (folder, mut loader) = game("name");
        let text = map_text("TEMPERATE", "", &[], &[]).replace("Name=Test Hills", "Name=");
        let path = save(&folder, "my hills.mpr", text.as_bytes());
        assert_eq!(loader.load(&path).unwrap().name, "my hills");
    }

    #[test]
    fn a_theater_in_another_case_loads() {
        let (folder, mut loader) = game("case");
        let text = map_text("Temperate", "", &[], &[]);
        let path = save(&folder, "a.map", text.as_bytes());
        assert!(loader.load(&path).is_ok());
    }

    #[test]
    fn an_unknown_theater_is_named() {
        let (folder, mut loader) = game("mars");
        let text = map_text("MARS", "", &[], &[]);
        let message = error(&mut loader, &save(&folder, "a.map", text.as_bytes()));
        assert!(message.contains("MARS"), "{message}");
    }

    #[test]
    fn the_theater_is_kept_between_maps() {
        let (folder, mut loader) = game("kept");
        let text = map_text("TEMPERATE", "", &[], &[]);
        let path = save(&folder, "a.map", text.as_bytes());
        let first = loader.load(&path).unwrap();
        let second = loader.load(&path).unwrap();
        assert!(Arc::ptr_eq(&first.ground, &second.ground));
    }

    #[test]
    fn tiles_past_the_catalogue_are_counted() {
        let (folder, mut loader) = game("past");
        let text = map_text("TEMPERATE", "", &[], &[(4, 3, 900, 0)]);
        let loaded = loader
            .load(&save(&folder, "a.map", text.as_bytes()))
            .unwrap();
        assert_eq!((loaded.missing_cells, loaded.past_catalogue), (1, 1));
        let plain = |cell: &&TerrainCell| matches!(cell.look, CellLook::Colour(_));
        assert_eq!(loaded.cells.iter().filter(plain).count(), 1);
        assert_eq!(
            loaded.problems,
            ["tile 900: past the end of the tile catalogue, cells: 1"]
        );
    }

    #[test]
    fn tiles_without_a_picture_are_named() {
        let ini = tiles_ini(&[("Clear", "1"), ("Cliff", "2"), ("", "1")]);
        let folder = write("load-named", vec![text_file("temperatmd.ini", &ini)]);
        let mut loader = Loader::new(Places {
            flag: Some(folder.path().to_path_buf()),
            working_dir: folder.path().to_path_buf(),
            vera_dir: None,
        });
        let tiles = [(4, 3, 2, 0), (4, 4, 2, 0), (3, 3, 3, 0)];
        let text = map_text("TEMPERATE", "", &[], &tiles);
        let loaded = loader
            .load(&save(&folder, "a.map", text.as_bytes()))
            .unwrap();
        assert_eq!((loaded.missing_cells, loaded.past_catalogue), (3, 0));
        assert_eq!(
            loaded.problems,
            [
                "tile 2 (cliff02.tem): no picture, cells: 2",
                "tile 3: no picture, cells: 1"
            ]
        );
    }

    #[test]
    fn a_packed_map_is_found_by_its_content() {
        let (folder, mut loader) = game("packed");
        let text = map_text("TEMPERATE", "", &[], &[]).replace("Name=Test Hills", "");
        let list = b"[MultiMaps]\n1=Amazon\n";
        for name in ["amazon.mmx", "amazon.YRO"] {
            // The archive names its map in its own way.
            let entries: [(&str, &[u8]); 2] =
                [("amazon.pkt", list), ("river.map", text.as_bytes())];
            let packed = build_mix(Form::Encrypted, &entries);
            let map = loader.load(&save(&folder, name, &packed)).unwrap();
            assert_eq!((map.name.as_str(), map.cells.len()), ("amazon", 21));
        }
    }

    #[test]
    fn an_archive_without_a_map_is_an_error() {
        let (folder, mut loader) = game("no-map");
        let list: [(&str, &[u8]); 1] = [("a.pkt", b"[MultiMaps]\n")];
        let empty = build_mix(Form::Encrypted, &list);
        let message = error(&mut loader, &save(&folder, "a.mmx", &empty));
        assert!(message.contains("a.mmx"), "{message}");
        assert!(message.contains("no map in it"), "{message}");
        // Cut short, and not an archive at all.
        for bytes in [&empty[..50], b"[Map]\nSize=0,0,4,3\n"] {
            let message = error(&mut loader, &save(&folder, "b.yro", bytes));
            assert!(message.contains("b.yro"), "{message}");
        }
    }

    #[test]
    fn a_map_of_another_kind_of_file_is_an_error() {
        let (folder, mut loader) = game("junk");
        let junk: Vec<u8> = (0..4096u32).map(|i| (i * i * 31 / 8) as u8).collect();
        let message = error(&mut loader, &save(&folder, "x.map", &junk));
        assert!(message.contains("x.map"), "{message}");
        let message = error(&mut loader, &folder.path().join("gone.map"));
        assert!(message.contains("gone.map"), "{message}");
    }

    #[test]
    fn the_game_is_looked_for_until_it_is_found() {
        let folder = Folder::new("map-view-load-later-settings");
        let text = map_text("TEMPERATE", "", &[], &[]);
        let path = save(&folder, "a.map", text.as_bytes());
        let (game, _) = game("later");
        let mut loader = Loader::new(Places {
            flag: None,
            working_dir: folder.path().to_path_buf(),
            vera_dir: None,
        });
        assert!(error(&mut loader, &path).contains("--game-dir"));
        let settings = format!("[Paths]\nGameDir={}\n", game.path().display());
        save(&folder, "VERA.INI", settings.as_bytes());
        assert!(loader.load(&path).is_ok());
    }
}
