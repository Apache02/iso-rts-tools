# map-view Stage 1 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `map-view` opens a `.map`, `.mpr` or `.yrm` file and shows its terrain, trees and overlays with art read from the installed game.

**Architecture:** `crates/mix` reads archives. `crates/game-files` finds the game, searches its archives and turns INI entries into tiles, palettes and picture names. `apps/map-view` places those as terrain cells and sprites, and draws them with the `gfx` renderers ported from the engine.

**Tech Stack:** Rust 2024, wgpu 30, egui 0.37, winit 0.30.13, clap 4; new: `blowfish`, `num-bigint`.

**Spec:** `docs/superpowers/specs/2026-12-23-map-view-design.md`

`ENGINE` below is `/home/apache02/Projects/Linux/RedAlert2`. It is read, never changed.

## Global Constraints

- No game files, or data derived from them, in the repository or a release. No test needs game files, not even an ignored one.
- Nothing is written into the game folder. `VERA.INI` is never written.
- No dependency on the engine's `sim`, `protocol` or `content`. No code copied from vera20k (GPL-3.0-only).
- New crates take `version`, `edition`, `publish` and `license` from the workspace.
- Malformed files give errors, never a panic. Sizes and offsets are checked before anything is allocated or sliced.
- Every task ends with `cargo test` of the crates it touches, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --check` passing.
- Project files are changed with Edit and Write, not through the shell. Copying an unchanged file from `ENGINE` with `cp` is fine.
- Work happens on the branch `map-view`. Commit messages end with `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>`. Nothing is pushed without being asked.

## Review Focus

1. `VERA.INI` names a folder that is gone or is not the game: the message names that file and that folder (Task 4).
2. A packed map (`.mmx`, `.yro`) is dropped on the window: the message says packed maps are not supported yet, not "section is missing" (Task 7).
3. A second map is dropped while the first is loading: the last one dropped is shown (Task 8).
4. A map names a theater in another case (`Snow`), or one that does not exist: the first opens, the second gives an error naming it (Tasks 5 and 7).
5. The tiles or sprites do not fit in one GPU texture: the map is still drawn, in plain cells or without sprites, and the panel says so (Task 8).

---

### Task 1: The `mix` crate

**Files:**
- Create: `crates/mix/Cargo.toml`, `crates/mix/src/lib.rs` (archive and errors), `crates/mix/src/key.rs` (RSA and Blowfish), `crates/mix/src/test_util.rs` (behind the feature `test-util`)
- Test: `crates/mix/tests/archive.rs`

**Interfaces:**
- Produces:

```rust
pub fn id(name: &str) -> u32;
#[derive(Clone)] pub struct Archive; // a range of a shared file or byte buffer, and its index
impl Archive {
    pub fn open(path: &Path) -> Result<Archive, MixError>;
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Archive, MixError>;
    pub fn len(&self) -> usize;
    pub fn is_empty(&self) -> bool;
    pub fn read(&self, name: &str) -> Option<Result<Vec<u8>, MixError>>;     // None: no such entry
    pub fn nested(&self, name: &str) -> Option<Result<Archive, MixError>>;
}
pub struct MixError { pub offset: u64, pub message: String }                 // Display, Error
// test_util
pub enum Form { Old, Plain, Checksum, Encrypted }
pub fn build_mix(form: Form, entries: &[(&str, &[u8])]) -> Vec<u8>;
```

Formats, all little-endian:

- Index: `u16` count, `u32` body size, then `(u32 id, u32 offset, u32 size)` for each entry. Offsets count from the end of the index.
- First `u16` not 0: the old form, where the index starts at byte 0.
- First `u16` 0: a `u16` of flags follows. Without bit 1 the index starts at byte 4. With it, bytes 4 to 84 are the key block and the index follows, encrypted and padded to 8 bytes; the body starts after the padding.
- The key: each 40-byte half of the block is a little-endian number, raised to 65537 modulo `0x51BCDA086D39FCE4565160D651713FA2E8AA54FA6682B04AABDD0E6AF8B0C1E6D1FB4F3DAA437F15`. The first 39 little-endian bytes of both results, joined, cut to 56, are the key of a standard (big-endian) Blowfish in ECB mode.
- `id`: CRC-32 (zlib's) of the upper-case name. When `len % 4 = r` is not 0, append the byte `r`, then `3 - r` copies of the character at `len - r`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn ids_match_the_games() {
    // One name of each length modulo four; the values are entries of the real archives.
    assert_eq!(mix::id("snow.mix"), 0xa226_651e);
    assert_eq!(mix::id("local.mix"), 0xa854_8fd9);
    assert_eq!(mix::id("gawall.shp"), 0x7d68_38fa);
    assert_eq!(mix::id("clear01.tem"), 0xb157_504f);
    assert_eq!(mix::id("LOCAL.MIX"), mix::id("local.mix"));
}

#[test]
fn every_form_gives_its_entries() {
    for form in [Form::Old, Form::Plain, Form::Checksum, Form::Encrypted] {
        let bytes = build_mix(form, &[("a.pal", b"one"), ("rules.ini", b"three")]);
        let archive = Archive::from_bytes(bytes).unwrap();
        assert_eq!(archive.len(), 2);
        assert_eq!(archive.read("A.PAL").unwrap().unwrap(), b"one");
        assert_eq!(archive.read("rules.ini").unwrap().unwrap(), b"three");
        assert!(archive.read("art.ini").is_none());
    }
}
```

Also:
- `a_nested_archive_reads_through_its_parent`: an `Encrypted` archive inside a `Plain` one, opened from a file with `open`.
- `every_truncation_is_an_error_or_a_smaller_archive`: for each form and each length `0..bytes.len()`, `from_bytes(bytes[..n])` and reading both names never panics.
- `an_entry_past_the_end_fails_alone`: with the last byte cut off, `rules.ini` gives `Some(Err(_))` and `a.pal` still reads.
- `a_count_larger_than_the_file_is_an_error`: `[0xff, 0xff, 0, 0, 0, 0]`.

- [ ] **Step 2: Run them:** `cargo test -p mix`. Expected: does not compile, `Archive` is not found.
- [ ] **Step 3: Implement.** The source is `Arc<Mutex<File>>` with seek and read, or `Arc<[u8]>`; a nested archive shares it with its own start and length, and may not reach past its parent. `build_mix(Encrypted)` uses 80 bytes of `0x01` as the key block: both halves are below the modulus, so no private key is needed.
- [ ] **Step 4: Run them again.** Expected: PASS.
- [ ] **Step 5: Commit** `feat: reader for MIX archives`.

---

### Task 2: Port `ini`, `mapfile` and `tmp`

**Files:**
- Create: `crates/ini`, `crates/mapfile`, `crates/tmp`, copied from `ENGINE/crates` with their tests. `mapfile/examples` stays behind.
- Modify: `crates/ini/src/lib.rs`
- Test: `crates/ini/tests` (the ported file, extended)

**Interfaces:**
- Produces: the crates' engine APIs, and `impl Ini { pub fn overlay(&mut self, over: &Ini) }`.

- [ ] **Step 1: Copy the crates** and run `cargo test -p ini -p mapfile -p tmp`. Expected: PASS, as in the engine.
- [ ] **Step 2: Write the failing test**

```rust
#[test]
fn an_overlay_replaces_and_adds_keys() {
    let mut rules = Ini::parse(b"[OverlayTypes]\n1=GASAND\n2=CYCL\n[GASAND]\nWall=yes\nImage=A\n");
    rules.overlay(&Ini::parse(b"[GASAND]\nImage=B\n[OverlayTypes]\n3=NEW\n[NEW]\nWall=no\n"));
    assert_eq!(rules.section("GASAND").unwrap().get("Wall"), Some("yes"));
    assert_eq!(rules.section("GASAND").unwrap().get("Image"), Some("B"));
    let types: Vec<_> = rules.section("OverlayTypes").unwrap().entries().map(|(_, v)| v).collect();
    assert_eq!(types, ["GASAND", "CYCL", "NEW"]);
    assert_eq!(rules.section("NEW").unwrap().get("Wall"), Some("no"));
}
```

- [ ] **Step 3: Run it.** Expected: FAIL, no method `overlay`.
- [ ] **Step 4: Implement `overlay`,** and keep a `HashMap<String, usize>` from section name to index beside the ordered list, used by `section` and `section_index`: the rules have thousands of sections.
- [ ] **Step 5: Run** `cargo test -p ini -p mapfile -p tmp`. Expected: PASS.
- [ ] **Step 6: Commit** `feat: INI, map and tile file parsers from the engine`.

---

### Task 3: Port the terrain and sprite renderers

**Files:**
- Create: `crates/gfx/src/terrain.rs`, `terrain/atlas.rs`, `terrain.wgsl`, `sprites.rs`, `sprites.wgsl`, unchanged from `ENGINE/crates/gfx/src`
- Modify: `crates/gfx/src/lib.rs` (`pub mod sprites; pub mod terrain;`), `crates/gfx/tests/offscreen.rs`

**Interfaces:**
- Produces: `gfx::terrain::{TerrainRenderer, TerrainCell, TilePicture, PictureId, CellLook, NO_TINT, cell_screen_center, snap_pan, CELL_WIDTH, CELL_HEIGHT, LEVEL_HEIGHT}` and `gfx::sprites::{SpriteRenderer, Sprite, SpriteFrame, FrameId, PaletteId}`, as in the engine.

- [ ] **Step 1: Add the engine's terrain and sprite tests** to `offscreen.rs`, from `terrain_palette` up to `a_label_is_pure_white_pixels_and_nothing_else`, with the helpers they use. The label and image tests stay behind.
- [ ] **Step 2: Run** `cargo test -p gfx`. Expected: does not compile, `gfx::terrain` is not found.
- [ ] **Step 3: Copy the modules** and declare them.
- [ ] **Step 4: Run** `cargo test -p gfx`. Expected: PASS (it needs a GPU; CI leaves this crate out).
- [ ] **Step 5: Commit** `feat: terrain and sprite renderers from the engine`.

---

### Task 4: Finding the game

**Files:**
- Create: `crates/game-files/Cargo.toml`, `crates/game-files/src/lib.rs`, `crates/game-files/src/locate.rs` (tests inside)

**Interfaces:**
- Produces:

```rust
pub struct Places { pub flag: Option<PathBuf>, pub working_dir: PathBuf, pub vera_dir: Option<PathBuf> }
impl Places { pub fn new(flag: Option<PathBuf>) -> Places }   // the real working and vera20k folders
pub fn locate(places: &Places) -> Result<PathBuf, LocateError>;
pub enum LocateError {
    NoPath { looked_in: Vec<PathBuf> },
    NotTheGame { dir: PathBuf, named_by: Option<PathBuf> },   // None: --game-dir
    BadFile { file: PathBuf, message: String },
}                                                             // Display, Error
pub(crate) fn find_file(dir: &Path, name: &str) -> Option<PathBuf>;   // ignoring case
```

`vera_dir` is `$XDG_DATA_HOME/VERA20k` when that variable is an absolute path, else `$HOME/.local/share/VERA20k`; on Windows `%LOCALAPPDATA%\VERA20k`. The first place that names a folder decides, even when the folder turns out wrong. A folder is the game when `find_file(dir, "ra2.mix")` finds something.

- [ ] **Step 1: Write the failing tests,** with folders under `std::env::temp_dir()` as in `apps/shp-view/src/main.rs`, and an empty `RA2.MIX` standing for the game:
  - `the_flag_wins`, then `the_working_folder`, then `the_vera_folder`: each names a different game folder and the expected one is returned.
  - `a_file_without_a_path_is_passed_over`: `[Paths]\nGameDir=\n` in the working folder, the vera folder's is used.
  - `values_are_read_as_vera_reads_them`, a table of `VERA.INI` bytes against the folder expected:

| Bytes | Folder |
|---|---|
| `[paths]\r\ngamedir = /g/Command & Conquer \r\n` | `/g/Command & Conquer` |
| `[Paths]\nGameDir=/g/Гра ; my copy\n` | `/g/Гра` |
| `[Paths]\nGameDir="/g/a;b "\n` | `/g/a;b ` |
| `[Paths]\nGameDir=games/ra2\n` | `<folder of the file>/games/ra2` |
| `[VERA]\nGameDir=/no\n[X]\nName=\xff\xfe\n[Paths]\nGameDir=/yes\n` | `/yes` |
| UTF-8 BOM, then `[Paths]\nGameDir=/g\n` | `/g` |

  - `a_folder_that_is_not_the_game_names_its_source`: the message holds both the `VERA.INI` path and the folder.
  - `with_no_path_the_message_helps`: the message holds both places looked in and `--game-dir`.

- [ ] **Step 2: Run** `cargo test -p game-files`. Expected: does not compile, `locate` is not found.
- [ ] **Step 3: Implement.** The value table is tested on a private `fn game_dir(bytes: &[u8], folder: &Path) -> Result<Option<PathBuf>, String>`; an unclosed quote or a value that is not UTF-8 is its error.
- [ ] **Step 4: Run them again.** Expected: PASS.
- [ ] **Step 5: Commit** `feat: find the game through VERA.INI or --game-dir`.

---

### Task 5: Searching the archives

**Files:**
- Create: `crates/game-files/src/game.rs`, `crates/game-files/src/theaters.rs`, `crates/game-files/src/test_util.rs` (feature `test-util`)
- Test: `crates/game-files/tests/search.rs`

**Interfaces:**
- Consumes: Task 1's `Archive` and `build_mix`, Task 4's `find_file`.
- Produces:

```rust
pub struct TheaterKind {
    pub id: &'static str, pub extension: &'static str, pub letter: char,
    pub tiles_ini: &'static str,          // "temperat"; "md" is added with Yuri's Revenge
    pub palettes: [&'static str; 3],      // tiles, objects, units
    pub archives: &'static [&'static str],
    pub yuri_only: bool,
}
pub fn theater_kind(id: &str) -> Option<&'static TheaterKind>;   // trimmed, ignoring case
pub struct Game;
impl Game {
    pub fn open(dir: &Path) -> Result<Game, GameError>;
    pub fn has_yuri(&self) -> bool;                              // ra2md.mix is there
    pub fn files(&self, theater: &'static TheaterKind) -> Result<Files, GameError>;
    pub warnings: Vec<String>                                    // archives that could not be read
}
pub struct Files;                                                // search order of one theater
impl Files {
    pub fn read(&self, name: &str) -> Option<Vec<u8>>;
    pub fn has_yuri(&self) -> bool;
    pub fn theater(&self) -> &'static TheaterKind;
}
pub struct GameError(pub String);                                // Display, Error
// test_util
pub fn write_game(dir: &Path, archives: &[(&str, &[(&str, &[u8])])]);  // names may be "ra2.mix/local.mix"
```

The table of theaters and the list of common archives are the spec's, "Search order". `yuri_only` is true for NEWURBAN, DESERT and LUNAR. For each outer archive, in the order `expandmd99` … `expandmd00`, `ra2md`, `ra2`, the archives nested in it come first (the theater's in the table's order, then the common ones) and then the archive itself.

- [ ] **Step 1: Write the failing tests:**
  - `later_patches_win`: `a.ini` in `expandmd01.mix`, `expandmd06.mix`, `ra2md.mix/localmd.mix` and `ra2.mix/local.mix`; removing the winner step by step gives them in the order 06, 01, localmd, local.
  - `only_the_theaters_own_archives_are_searched`: `gawall.shp` only in `ra2.mix/snow.mix` is found for SNOW and not for TEMPERATE.
  - `theaters_match_ignoring_case`: `theater_kind("Snow")` has the letter `A`; `theater_kind("MARS")` is `None`.
  - `a_yuri_theater_needs_yuris_revenge`: without `ra2md.mix`, `files` for DESERT is an error containing `Yuri's Revenge`, and for SNOW it works.
  - `a_broken_patch_is_a_warning`: garbage in `expandmd02.mix` gives one warning naming it; garbage in `ra2.mix` is an error.
  - `archive_names_ignore_case`: a folder with `RA2.MIX` opens.
- [ ] **Step 2: Run** `cargo test -p game-files`. Expected: does not compile.
- [ ] **Step 3: Implement.** An entry that is there but cannot be read is skipped, and the search goes on.
- [ ] **Step 4: Run them again.** Expected: PASS.
- [ ] **Step 5: Commit** `feat: search the game's archives`.

---

### Task 6: Theaters and object types

**Files:**
- Create: `crates/game-files/src/theater.rs`, `crates/game-files/src/types.rs`
- Test: `crates/game-files/tests/theater.rs`, `crates/game-files/tests/types.rs`

**Interfaces:**
- Consumes: `Files`, `Ini::overlay`, `mapfile::TileSets`, `tmp::Template`, `palette::Palette`, `shp::Shp`.
- Produces:

```rust
pub struct Theater { pub kind: &'static TheaterKind, pub sets: TileSets,
                     pub palettes: [Palette; 3],               // indexed by PaletteKind
                     pub broken: Vec<String> }                 // "<file>: <error>"
impl Theater {
    pub fn load(files: &Files) -> Result<Theater, GameError>;
    pub fn tile_count(&self) -> usize;
    pub fn variants(&self, tile: u16) -> &[tmp::Template];
    pub fn variant_for(&self, tile: u16, x: i16, y: i16) -> Option<usize>;
    pub fn tile_file(&self, tile: u16, x: i16, y: i16) -> Option<&str>;
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PaletteKind { Tiles = 0, Objects = 1, Units = 2 }
pub struct Placing { pub palette: PaletteKind, pub y_offset: i32, pub height: u8,
                     pub shadow: bool, pub frame_shift: u8 }
pub struct Types;
impl Types {
    pub fn load(files: &Files, map: &Ini) -> Result<Types, GameError>;
    pub fn overlay_name(&self, number: u8) -> Option<&str>;
    pub fn overlay_placing(&self, name: &str) -> Placing;
    pub fn object_placing(&self, name: &str) -> Placing;
    pub fn overlay_picture(&self, files: &Files, name: &str) -> Result<Option<Shp>, String>;
    pub fn object_picture(&self, files: &Files, name: &str) -> Result<Option<Shp>, String>;
}
```

- `Theater::load` follows `ENGINE/crates/content/src/theater.rs`: `variant_for` with its hash and constants, the plain file and then `a` to `g`, files of another cell size skipped, the limit of tile numbers. Files come from `files.read` as `<FileName><NN>[a-g].<ext>`, lower case. A missing palette or tiles INI is an error naming the file.
- `Types::load` reads `rulesmd.ini` and `artmd.ini`, or `rules.ini` and `art.ini` without Yuri's Revenge, and lays the map's INI over the rules.
- `overlay_placing` is the spec's placement table, first matching row, and the seven `frame_shift` exceptions. `object_placing` gives units, −9 with `SpawnsTiberium=yes`, else tiles, 0; both with shadow.
- The picture is `Image=` or the name. Its file is chosen by the art INI as the spec says; a terrain object is always `<picture>.<ext>`. `yes`, `true` and `1` count as yes, ignoring case.

- [ ] **Step 1: Write the failing tests.** In `theater.rs`:
  - The engine's tests of `variant_for`, over `write_game`.
  - `tiles_come_in_order_of_their_sets`: sets `Clear` (2 tiles) and `Cliff` (1): `tile_file(2, 0, 0) == Some("cliff01.tem")`.
  - `a_broken_tile_is_listed_and_the_rest_load`, `a_missing_palette_is_named`.

  In `types.rs`:

```rust
#[test]
fn new_theater_pictures_fall_back_to_the_generic_one_and_the_plain_one() {
    // art: [GAWALL] NewTheater=yes. Each file is an SHP of its own width.
    // TEMPERATE with gtwall, ggwall and gawall: gtwall; without gtwall: ggwall; without both: gawall.
}

#[test]
fn placing_follows_the_rules() {
    let p = |name| types.overlay_placing(name);
    assert_eq!((p("TIB01").palette, p("TIB01").y_offset), (PaletteKind::Objects, -12)); // Tiberium=yes
    assert_eq!((p("GAWALL").palette, p("GAWALL").y_offset), (PaletteKind::Units, -12)); // Wall=yes
    assert_eq!(p("CRATE").y_offset, -12);
    assert_eq!(p("TRACKS01").y_offset, -1);                                            // Land=Railroad
    assert_eq!((p("BRIDGE1").y_offset, p("BRIDGE1").height, p("BRIDGE1").shadow), (-16, 4, false));
    assert_eq!((p("BRIDGEB2").y_offset, p("BRIDGEB2").frame_shift), (-31, 1));
    assert_eq!((p("LOBRDG05").height, p("LOBRDG05").shadow), (1, true));
    assert_eq!((p("TIB2_14").frame_shift, p("TIB2_13").frame_shift), (1, 0));
}
```

  - `an_image_key_names_the_picture`: `[BRIDGE1] Image=BRIDGE`, `[BRIDGE] Theater=yes` in art, `bridge.tem`.
  - `the_map_overrides_the_rules`: a map with `[TROCK01] Image=TROCK02` gets the other picture.
  - `an_ore_tree_uses_the_units_palette`, `an_overlay_number_past_the_list_has_no_name`.
- [ ] **Step 2: Run** `cargo test -p game-files`. Expected: does not compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run them again.** Expected: PASS.
- [ ] **Step 5: Commit** `feat: theaters, rules and art from the game's files`.

---

### Task 7: Loading a map into cells and sprites

**Files:**
- Create: `apps/map-view/Cargo.toml`, `apps/map-view/src/lib.rs`, `src/load.rs`, `src/tiles.rs`, `src/objects.rs`, `apps/map-view/examples/check_maps.rs`
- Test: inside the modules

**Interfaces:**
- Consumes: Tasks 2 to 6.
- Produces:

```rust
pub struct TileLibrary { pub pictures: Vec<TilePicture>, /* looks */ }
impl TileLibrary { pub fn new(theater: &Theater) -> TileLibrary;
                   pub fn look(&self, theater: &Theater, cell: &IsoCell) -> Option<CellLook>; }
pub struct Ground { pub theater: Theater, pub library: TileLibrary, pub files: Files }
pub struct ObjectSprites { pub frames: Vec<SpriteFrame>, pub objects: Vec<Sprite>, pub overlays: Vec<Sprite>,
                           pub problems: Vec<String> }
pub struct LoadedMap { pub name: String, pub map: MapFile, pub types: Types, pub ground: Arc<Ground>,
                       pub cells: Vec<TerrainCell>, pub sprites: ObjectSprites,
                       pub missing_cells: usize, pub past_catalogue: usize, pub problems: Vec<String> }
pub struct Loader;                               // keeps the open Game and the last Ground
impl Loader { pub fn new(places: Places) -> Loader;
              pub fn load(&mut self, path: &Path) -> Result<LoadedMap, String>; }
```

- `tiles.rs` is `ENGINE/apps/engine/src/tiles.rs` without `TileInfo`. A cell without a look is `CellLook::Colour(mapfile::cell_colour(..))` and counts in `missing_cells`; it also counts in `past_catalogue` when its tile number is at or past `tile_count`.
- `objects.rs` takes the placement code of the engine's `objects.rs` (`cell_place`, `frame_top_left`, `add_frame`, the bodies of `new` and `overlay_sprites`), without animation, buildings and units. Palette ids are `PaletteKind as u8`. Each missing picture, broken picture, unknown overlay number and frame past the end gives one line in `problems`.
- `name` is `[Basic] Name=`, else the file's stem.
- The game is looked for at each `load` until it is found, so mending `VERA.INI` needs no restart. The `Ground` is reused while the theater stays the same.

- [ ] **Step 1: Write the failing tests:**
  - The engine's tests of `tiles.rs`, and those of `objects.rs` about terrain objects and overlays, over `write_game`.
  - `loads_a_map`: a synthetic TEMPERATE map with one tree and one ore overlay gives a cell for every position of the grid, no problems, and body and shadow sprites for both; the ore's palette is `PaletteKind::Objects as u8`.
  - `a_theater_in_another_case_loads` (`Theater=Temperate`); `an_unknown_theater_is_named` (`MARS` in the error).
  - `the_theater_is_kept_between_maps`: two loads give `Arc::ptr_eq` grounds.
  - `tiles_past_the_catalogue_are_counted`: `past_catalogue == 1` and the map still loads.
  - `a_packed_map_says_so`: files named `a.mmx` and `a.YRO` give an error containing `packed maps`.
  - `a_map_of_another_kind_of_file_is_an_error`: random bytes named `x.map`; the error holds the file name.
- [ ] **Step 2: Run** `cargo test -p map-view`. Expected: does not compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run them again.** Expected: PASS.
- [ ] **Step 5: Write `examples/check_maps.rs`:** `check_maps <game dir> <map>...` loads each map with one `Loader` and prints a line per map with something missing (`<file>: <missing_cells> cells, <past_catalogue> past the catalogue; <problems>`), then `<n> maps, <n> failed`. It exits with 1 when a map fails to load.
- [ ] **Step 6: Run it on real maps,** the two installations at the same time. Release build:

```bash
cargo build --release -p map-view --example check_maps
run() { find ~/ra2/maps "$ENGINE/data/maps" -type f \( -iname '*.map' -o -iname '*.yrm' -o -iname '*.mpr' \) -print0 |
        xargs -0 target/release/examples/check_maps "$1"; }
run ~/ra2 & run ~/.local/share/Steam/steamapps/common/"Command & Conquer Red Alert II" & wait
```

Expected: 0 failed in both. With `~/ra2` no cell is past the catalogue; with the Steam copy only two maps of `~/ra2/maps` have such cells (one NEWURBAN, one URBAN), in under 1% of their cells. Any other missing picture is looked into before going on.

- [ ] **Step 7: Commit** `feat(map-view): load maps with the game's art`.

---

### Task 8: The window

**Files:**
- Create: `apps/map-view/src/main.rs`, `src/app.rs` (window and events), `src/camera.rs`, `src/scene.rs` (renderers, camera, zoom), `src/panel.rs`
- Modify: `crates/viewer/src/lib.rs` (`color_format`, `present_with`, back from the engine's version)

**Interfaces:**
- Consumes: `Loader`, `LoadedMap`, `viewer::Graphics`, `viewer::notice`.
- Produces: the program `map-view [FILE] [--game-dir DIR]`, and

```rust
// viewer
impl Graphics { pub fn color_format(&self) -> wgpu::TextureFormat;
                pub fn present_with(&mut self, panel: Panel, draw: impl FnOnce(&mut gfx::Renderer,
                    &wgpu::Device, &wgpu::Queue, &mut wgpu::CommandEncoder,
                    &wgpu::TextureView, &wgpu::TextureView)); }
// camera, beside the engine's functions
pub fn playable_bounds(corners: [[i32; 2]; 2]) -> Bounds;
pub fn cell_at(map: &MapFile, scene: [f32; 2]) -> Option<&IsoCell>;
// app
struct Loads { latest: u64, .. }                      // numbers requests; only the latest result counts
```

- `camera.rs` is the engine's, with `Bounds::from_rect` replaced by `playable_bounds`: between the centres of the two corner cells at level 0, 30 pixels further left and 45 further down (`ENGINE/crates/land/src/area.rs`).
- `cell_at` picks the nearest cell, largest `x + y`, whose diamond raised by its level contains the point.
- The scene draws as the engine's `Scene::draw` does, terrain and then sprites, in a viewport of the window's size, with the panel's shift added to the pan.
- The view stays in `playable_bounds`; with "Whole map" on, in `Bounds::around_cells` of all cells.
- Loading runs on one worker thread that owns the `Loader` and takes `(number, path)` from a channel; results come back through winit's `EventLoopProxy`. While a load runs the window says `Loading…`. An error keeps the map shown before.
- When `set_tiles` fails, every cell is drawn in its colour; when `set_frames` fails, sprites are not drawn. Each adds a line to the panel: `The tiles do not fit in this graphics card's textures` and `The objects do not fit in this graphics card's textures`.
- The panel is on the right, as sketched in the spec. For a map with `past_catalogue > 0` it says `The installed tile catalogue is older than this map needs`. `problems` go to the terminal, their count to the panel.
- Without a file: `Drop a .map, .mpr or .yrm file here`. A `LocateError` is shown at start as well.
- Keys: arrows pan while held, `Escape` quits. Dragging with the middle or right button pans; the wheel zooms around the pointer.

- [ ] **Step 1: Write the failing tests:**
  - The engine's tests of `camera.rs`.
  - `playable_bounds_reach_left_and_down`: `playable_bounds([[6, 13], [16, 12]])` is `min [-240, 285]`, `max [120, 465]`.
  - `the_cell_under_a_point_counts_its_level`: a raised cell in front of a flat one is picked where its diamond covers the other's; a point off the map gives `None`.
  - `only_the_latest_load_counts`: of requests 1 and 2, the result of 1 is ignored, whichever comes first.
  - `cli_defaults` and `cli_takes_a_game_folder`, as in `shp-view`.
- [ ] **Step 2: Run** `cargo test -p map-view`. Expected: does not compile.
- [ ] **Step 3: Implement,** `viewer` first: `present` becomes a call of `present_with`.
- [ ] **Step 4: Run** `cargo test --workspace`. Expected: PASS.
- [ ] **Step 5: Look at it.** Start the release build on the user's display with one map of each theater from `~/ra2/maps`, take a picture of its window and compare it with the engine's picture of the same map (`cd "$ENGINE" && cargo run --release -p engine -- <map>`). Check: no gaps between tiles, trees and ore on their cells, walls joined, bridges at the right height, objects hidden behind nearer cliffs. Then start it with no file, with `--game-dir /tmp`, and with an `.mmx`, and read the messages.
- [ ] **Step 6: Check that `vxl-view` and `shp-view` still draw,** as `present` changed.
- [ ] **Step 7: Commit** `feat: map-view`.

---

### Task 9: Release files

**Files:**
- Modify: `install.sh`, `.github/workflows/build.yml`, `README.md`

- [ ] **Step 1: `build.yml`:** add `-p map-view` to the Linux and Windows `packages`, and `map-view` to the loop that copies programs.
- [ ] **Step 2: `install.sh`:** add `map-view` to `PROGRAMS`. After unpacking, a program the archive lacks is left out of the list with the message `<version> has no <program>`; when none is left the script fails. Update the comment on its first line.
- [ ] **Step 3: Test `install.sh`** with a stand-in `curl` in a throwaway `HOME`, two cases at the same time: an archive with all five programs installs five; one without `map-view` installs four, prints the message and exits with 0.
- [ ] **Step 4: `README.md`:** a row for `map-view` in the table (Linux, Windows), its command, and a section "The game's files": `--game-dir`, the `VERA.INI` in the working directory and in vera20k's folder, the `[Paths] GameDir` example, and that packed `.mmx` and `.yro` maps, buildings and units are not shown yet.
- [ ] **Step 5: Run everything:** `cargo test --workspace`, clippy, `cargo fmt --check`, `cargo build --release --workspace`. Expected: all pass.
- [ ] **Step 6: Commit** `feat: package map-view`.
