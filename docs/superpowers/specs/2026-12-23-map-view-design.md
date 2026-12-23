# map-view: a map viewer that reads the installed game

Status: approved. Stage 1 is designed in full; stages 2 and 3 get their own short
designs when their turn comes.

## Intent

Open an original-format map file (`.map`, `.mpr`, `.yrm`) and see it as the game draws it,
without the game's files being copied or converted. The pictures and rules come from the user's
own installation of Red Alert 2 / Yuri's Revenge: INI files and art inside its MIX archives. The
map renderer comes from the owner's engine project, `RedAlert2` (iso-rts-engine).

## Decided by the owner

- Resources come from the installed game, not from the engine's `data/`.
- The path to the game comes from vera20k's `VERA.INI` or `--game-dir`. The project keeps no
  configuration of its own.
- Rules and art are read from INI files in MIX archives, not from YAML.
- Approach 1 below, in three stages.

## Goals

1. **Stage 1:** archives, finding the game, terrain, terrain objects (trees, ore trees), overlays
   (ore, gems, walls, rocks, bridges), panning and zoom.
2. **Stage 2:** buildings, vehicles and infantry in their owners' colours.
3. **Stage 3:** a minimap, and maps packed in `.mmx` / `.yro`.

Each stage can be released by itself.

## Non-goals

- Editing maps, simulation, sound, AI, triggers.
- Mod loaders (Ares, Phobos), and Tiberian Sun or Red Alert 1 archives.
- Extracting files from archives.
- File manager thumbnails and file associations for maps. `.map` is used by many programs, so
  this needs a decision of its own.
- The map's `[Lighting]`: terrain is drawn at full brightness, as the engine does.

## Must not happen

- Game files, or anything derived from them, in the repository, the tests or a release.
- Anything written into the game folder.
- A dependency on the engine's `sim`, `protocol` or `content`.

## Approaches

| | Trade-off |
|---|---|
| **1. Own resource layer, renderer from RedAlert2 (chosen)** | Small code that fits the existing crates. The step from INI entries to pictures (palettes, offsets, theater names) is written anew |
| 2. Resource code from vera20k | Its archive reader works today, but is tied to its mod support, and is GPL-3.0-only while this project is GPL-3.0-or-later |
| 3. Convert archives to `data/`, take the engine nearly whole | Least new rendering code, but keeps the YAML, copies hundreds of megabytes and brings the simulation along |

vera20k may be read to understand the formats. No code is copied from it.

## Finding the game

The project has no configuration file of its own. The first of these that names a folder is used:

1. `--game-dir <dir>`;
2. `VERA.INI` in the working directory;
3. `VERA.INI` in vera20k's settings folder: `$XDG_DATA_HOME/VERA20k` (by default
   `~/.local/share/VERA20k`), on Windows `%LOCALAPPDATA%\VERA20k`.

```ini
[Paths]
GameDir=/home/user/ra2
```

- A `VERA.INI` without `GameDir`, or with an empty one, is passed over.
- The value is read as vera20k reads it: section, key and file name ignoring case, UTF-8, a
  comment from `;` unless the value is in quotes, a relative path from the file's folder. The
  rest of the file may hold bytes that are not UTF-8. The `ini` crate reads Latin-1, so this is a
  small reader of its own.
- vera20k's other ways to move its settings (`--settings-dir`, `SettingsDir`, `InstallDir`,
  environment variables) are not followed.
- With no path, or a folder without `ra2.mix`, the window opens and says where it looked and
  names `--game-dir`. `VERA.INI` is never written.

## What the archives look like

Checked on the owner's two installations (a patched folder and Steam):

- **Header:** `u16` 0, then flags: bit 0 checksum, bit 1 encrypted. All three forms occur:
  flags 0 (`expandmd06.mix`), 1 (most theater archives) and 3 (`ra2.mix`, `ra2md.mix`). A
  non-zero first `u16` is the old header, where it is the file count.
- **Encryption** covers only the index: Blowfish ECB, with a 56-byte key made from an 80-byte
  block by RSA with the publicly documented key.
- **Names** are not stored. An entry's id is the CRC-32 of the upper-case name, padded to four
  bytes: when the length is not a multiple of four, the remainder as a byte, then copies of the
  first character of the last incomplete group.
- **Archives nest:** `ra2.mix` holds `local.mix`, `cache.mix`, `isotemp.mix` and so on.

### Search order

The first match wins:

1. `expandmd99.mix` … `expandmd00.mix`, highest number first;
2. archives nested in `ra2md.mix`, then `ra2md.mix` itself;
3. archives nested in `ra2.mix`, then `ra2.mix` itself.

Loose files in the game folder are not read in stage 1. Names in the folder are matched ignoring
case: Steam has `MULTI.MIX` where the other copy has `multi.mix`.

**Only the archives of the map's own theater are searched.** `gawall.shp` exists in `snow.mix`
alone, so a search through every archive would put the snow wall on any map.

| Theater | Extension, letter | Tiles INI | Palettes: tiles, objects, units | Archives, first wins |
|---|---|---|---|---|
| TEMPERATE | `tem`, T | `temperatmd` | `isotem`, `temperat`, `unittem` | `isotemmd`, `isotemp`, `temperat`, `tem` |
| SNOW | `sno`, A | `snowmd` | `isosno`, `snow`, `unitsno` | `isosnomd`, `snowmd`, `isosnow`, `snow`, `sno` |
| URBAN | `urb`, U | `urbanmd` | `isourb`, `urban`, `uniturb` | `isourbmd`, `isourb`, `urban`, `urb` |
| NEWURBAN | `ubn`, N | `urbannmd` | `isoubn`, `urbann`, `unitubn` | `isoubnmd`, `isoubn`, `urbann`, `ubn` |
| DESERT | `des`, D | `desertmd` | `isodes`, `desert`, `unitdes` | `isodesmd`, `isodes`, `desert`, `des` |
| LUNAR | `lun`, L | `lunarmd` | `isolun`, `lunar`, `unitlun` | `isolunmd`, `isolun`, `lunar`, `lun` |

Common archives: `cachemd`, `localmd`, `conqmd`, `genermd`, `isogenmd`, `ntrlmd`, `cache`,
`local`, `conquer`, `generic`, `isogen`, `neutral`.

Without `ra2md.mix` the plain RA2 names are used (`rules.ini`, `art.ini`, `temperat.ini`), and a
map of a Yuri's Revenge theater gives an error that says so.

## From INI to pictures

- **Rules** are `rulesmd.ini` with the map's own sections laid over it, key by key. The engine
  ignores these overrides; here they apply.
- **Tiles:** `<FileName><NN>[a-g].<ext>` for each set of the tiles INI. The variant is chosen by
  cell position, so a map looks the same on every run. Bridge sets always use the first.
- **Terrain objects:** `<name>.<ext>`, tiles palette. Those with `SpawnsTiberium=yes` use the
  units palette, 9 pixels higher.
- **Overlays:** the number is a position in `[OverlayTypes]`, the picture is `Image=` or the
  type's own name. The art INI chooses the file:
  - `Theater=yes`: `<picture>.<ext>`;
  - `NewTheater=yes`: `<picture>.shp` with the second letter replaced by the theater's, then by
    `G`, then unchanged;
  - neither: `<picture>.shp`.

Placement of overlays is not in the INI files. The engine's values, which follow
WorldAlteringEditor, move into a table in code, chosen by the type's rules:

| Types | Palette | Offset | Height | Shadow |
|---|---|---|---|---|
| `Tiberium=yes` | objects | −12 | 0 | yes |
| `Wall=yes` | units | −12 | 0 | yes |
| `CRATE`, `WCRATE` | tiles | −12 | 0 | yes |
| `Land=Railroad` | tiles | −1 | 0 | yes |
| `BRIDGE1`, `BRIDGEB1`, `RAILBRDG1` | tiles | −16 | 4 | no |
| `BRIDGE2`, `BRIDGEB2`, `RAILBRDG2` | tiles | −31 | 4 | no |
| `LOBRD*` | tiles | 0 | 1 | yes |
| everything else | tiles | 0 | 0 | yes |

For `BRIDGEB2` and the ore types `TIB02`, `TIB14`, `TIB2_02`, `TIB2_14`, `TIB3_02` and `TIB3_14`
the frame drawn is the data byte plus one, round the body frames. The table and these exceptions
match the engine's overlay data in full.

## Parts

| Part | What it does | Origin |
|---|---|---|
| `crates/mix` | Reads an archive's index and entries, nested ones too. Reads entries on demand, never a whole archive into memory | new; `blowfish` and `num-bigint` |
| `crates/game-files` | Finding the game, search order, theaters, rules and art, a type's picture | new |
| `crates/ini` | INI parsing | RedAlert2, plus laying one file over another and an index of sections (the rules have thousands) |
| `crates/mapfile`, `crates/tmp` | Map and tile formats | RedAlert2, unchanged |
| `crates/gfx` | `terrain` and `sprites` with their shaders | RedAlert2, the modules left out of the first port |
| `apps/map-view` | Window, camera, scene, panel | `camera.rs` and `tiles.rs` from the engine; the scene is new |

`land` is not needed in stage 1: it answers whether a cell can be entered or built on. `images`
and `labels` of `gfx` stay behind as well.

## The program

`map-view [FILE] [--game-dir DIR]`. As in the other viewers, it starts without a file and takes
one dropped on the window.

```text
+------------------+--------------------------------------------+
| Lost Lake        |                                            |
| TEMPERATE 96x104 |                                            |
|                  |                                            |
| [x] Overlays     |              the map                       |
| [x] Trees        |                                            |
|                  |                                            |
| Cell 54,61 lvl 2 |                                            |
| clear01.tem      |                                            |
| TIB01, frame 7   |                                            |
|                  |                                            |
| ! 12 cells have  |                                            |
|   no picture     |                                            |
+------------------+--------------------------------------------+
```

- The arrow keys and dragging with the middle button pan. While the right button is held, the
  view scrolls towards the pointer, faster the further it is from where the button went down, as
  in the engine. The wheel zooms in whole steps around the pointer. The view starts at the
  centre of the playable area (`LocalSize`), which has a border; the whole map is always shown.
- Loading runs outside the window's thread, with "Loading…" in the window.
- Opening another map of the same theater does not read the theater again.

### When something is wrong

- **No game path, a bad map, a missing theater:** a message in the window, which stays open.
- **A missing or damaged picture:** the rest of the map is drawn, the cell in a plain colour. The
  panel gives the count, the terminal the names.
- **A tile number past the end of the catalogue:** the Steam copy has all six theaters, but no
  `expandmd06.mix`, whose catalogues are larger (NEWURBAN: 2109 tiles against 1175). This is rare:
  of the owner's 267 maps, two (one NEWURBAN, one URBAN) use such tiles, in under 1% of their
  cells, and none of the 53 official ones does. The message says the installed tile catalogue is
  older than the map needs.
- **Damaged archives and maps** give errors, never a crash: sizes and offsets are checked before
  use.

## Tests

Everything is synthetic: an empty checkout has no game files, and no test asks for them.

- `mix`: all header forms, nesting, names of every length modulo four, truncated files. An
  encrypted fixture needs no private key: any key block below the modulus gives some Blowfish
  key, and the test encrypts its index with that.
- `game-files`: search order, the theater's archives only, `NewTheater` names, rule overrides,
  the order of the places the game's path comes from, `VERA.INI` paths with spaces, quotes and
  non-Latin letters.
- The tests of the ported crates come along.

Checked by hand before release, on the owner's machine:

- every map in RedAlert2's `data/maps` and the 267 in the game folder's `maps`, which cover all
  six theaters, is loaded without a crash with both installations, and the cells and objects
  without a picture are listed;
- one map of each theater is compared with the engine's picture. The theater name in a map is
  matched ignoring case (one of them says `Snow`).

## Release

`map-view` joins the workspace, the archives built by `build.yml` and the programs of
`install.sh`. `install.sh` has to keep working with `VERSION=v0.1.0`, whose archive lacks it. The
README describes `--game-dir` and `VERA.INI`.

## Later stages

- **Stage 2** ports the engine's `structures`, `vehicles`, `infantry` and `voxels` without the
  simulation. House colours come from `[Colors]`, building layers from the art INI
  (`ActiveAnim` and the rest), shown still.
- **Stage 3:** an `.mmx` or `.yro` is an encrypted MIX of two files, the map and a `.pkt`. The map
  is usually `<name>.map`, but not in `amazon.mmx`, so it is found by its content
  (`[IsoMapPack5]`). Of 53 such files in the owner's folder, 52 follow the usual name.

## Left to the builder

Module boundaries inside the crates, error types, how entries are cached, and the panel's exact
wording.
