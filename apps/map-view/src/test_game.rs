//! A small synthetic installation and maps for the tests of this crate.

use game_files::test_util::{Folder, TestFile, temperate, tiles_ini, write_yuri};
use game_files::{Files, Game, theater_kind};
use mapfile::test_util::{encode_iso, encode_overlays};
use shp::test_util::{TestFrame, build_shp, rle_frame};
use tmp::test_util::{TestTile, build_tmp};

/// The rules every test game has: overlay 0 is ore, 1 a high bridge and 2 a shifted bridge.
const RULES: &str = "[OverlayTypes]\n1=ORE\n2=BRIDGE2\n3=BRIDGEB2\n[ORE]\nTiberium=yes\n\
                     [TIBTRE01]\nSpawnsTiberium=yes\n";

/// A 6×4 picture whose frames are 2×1 at (1, 2) with the given indices.
pub fn picture(name: &str, indices: &[u8]) -> TestFile {
    let frames: Vec<TestFrame> = indices
        .iter()
        .map(|&index| TestFrame {
            rect: [1, 2, 2, 1],
            flags: 3,
            data: Some(rle_frame(&[index, index], 2)),
        })
        .collect();
    (name.to_string(), build_shp([6, 4], &frames))
}

/// A TEMPERATE installation with one tile, `clear01.tem`, and these files.
pub fn write(name: &str, files: Vec<TestFile>) -> Folder {
    let folder = Folder::new(&format!("map-view-{name}"));
    let mut all = temperate(&tiles_ini(&[("Clear", "1")]), RULES, "");
    all.push((
        "clear01.tem".to_string(),
        build_tmp([1, 1], &[Some(TestTile::plain(3))]),
    ));
    all.extend(files);
    write_yuri(folder.path(), all);
    folder
}

pub fn files(folder: &Folder) -> Files {
    Game::open(folder.path())
        .unwrap()
        .files(theater_kind("TEMPERATE").unwrap())
        .unwrap()
}

/// A map 4×3 cells in size, whose cell (3, 4) is at level 2, with these `[Terrain]` lines,
/// overlays `(x, y, number, data)` and tiles `(x, y, tile, level)`.
pub fn map_text(
    theater: &str,
    terrain: &str,
    overlays: &[(i16, i16, u8, u8)],
    tiles: &[(i16, i16, i32, u8)],
) -> String {
    let mut cells = vec![(3, 4, 0, 2)];
    cells.extend_from_slice(tiles);
    let (numbers, data) = encode_overlays(overlays);
    format!(
        "[Basic]\nName=Test Hills\n[Map]\nSize=0,0,4,3\nLocalSize=1,1,2,1\nTheater={theater}\n\
         [IsoMapPack5]\n{}\n[OverlayPack]\n{numbers}\n[OverlayDataPack]\n{data}\n\
         [Terrain]\n{terrain}\n",
        encode_iso(&cells)
    )
}
