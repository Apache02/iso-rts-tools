//! Builds synthetic installations for tests.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use mix::test_util::{Form, build_mix};

/// The name and the content of a file.
pub type TestFile = (String, Vec<u8>);

/// An empty folder for one test, removed when dropped.
pub struct Folder(PathBuf);

impl Folder {
    /// `name` has to differ between tests that run at the same time.
    pub fn new(name: &str) -> Folder {
        let dir = std::env::temp_dir().join(format!("iso-rts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the temporary folder can be created");
        Folder(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Writes archives into `dir`. `ra2.mix/local.mix` is an archive nested in `ra2.mix`.
pub fn write_game(dir: &Path, archives: &[(&str, Vec<TestFile>)]) {
    let mut outer: BTreeMap<&str, Vec<TestFile>> = BTreeMap::new();
    for (name, files) in archives {
        match name.split_once('/') {
            Some((parent, nested)) => {
                let nested = (nested.to_string(), archive(files));
                outer.entry(parent).or_default().push(nested);
            }
            None => outer.entry(name).or_default().extend(files.iter().cloned()),
        }
    }
    for (name, files) in outer {
        std::fs::write(dir.join(name), archive(&files)).expect("the archive can be written");
    }
}

/// A file of text.
pub fn text_file(name: &str, text: &str) -> TestFile {
    (name.to_string(), text.as_bytes().to_vec())
}

/// A tiles INI with one `[TileSetNNNN]` per `(FileName, TilesInSet)`; an empty name leaves
/// `FileName` out.
pub fn tiles_ini(sets: &[(&str, &str)]) -> String {
    let mut text = String::new();
    for (index, (name, count)) in sets.iter().enumerate() {
        text.push_str(&format!("[TileSet{index:04}]\n"));
        if !name.is_empty() {
            text.push_str(&format!("FileName={name}\n"));
        }
        text.push_str(&format!("TilesInSet={count}\n"));
    }
    text
}

/// A palette whose 256 colours are all this 6-bit grey.
pub fn grey_palette(value: u8) -> Vec<u8> {
    vec![value; 3 * 256]
}

/// The 6-bit greys of the palettes [`temperate`] writes: tiles, objects, units.
pub const TEST_GREYS: [u8; 3] = [10, 20, 30];

/// The files a TEMPERATE map needs with Yuri's Revenge: a tiles INI, the palettes, rules and art.
pub fn temperate(tiles_ini: &str, rules: &str, art: &str) -> Vec<TestFile> {
    let mut files = vec![
        text_file("temperatmd.ini", tiles_ini),
        text_file("rulesmd.ini", rules),
        text_file("artmd.ini", art),
    ];
    for (name, grey) in ["isotem.pal", "temperat.pal", "unittem.pal"]
        .iter()
        .zip(TEST_GREYS)
    {
        files.push((name.to_string(), grey_palette(grey)));
    }
    files
}

/// Writes an installation with Yuri's Revenge that holds these files.
pub fn write_yuri(dir: &Path, files: Vec<TestFile>) {
    write_game(dir, &[("ra2.mix", Vec::new()), ("ra2md.mix", files)]);
}

fn archive(files: &[TestFile]) -> Vec<u8> {
    let entries: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
        .collect();
    build_mix(Form::Plain, &entries)
}
