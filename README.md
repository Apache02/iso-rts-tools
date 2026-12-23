# iso-rts-tools

Viewers and thumbnailers for VXL voxel models and SHP sprites, the formats used by
Tiberian Sun, Red Alert 2 and their mods, and a viewer for the maps of Red Alert 2 and
Yuri's Revenge.

| Program | What it does | Platforms |
|---|---|---|
| `vxl-view` | Shows a VXL model: rotate, facings, sections, light, team colour, zoom | Linux, Windows |
| `shp-view` | Plays the frames of an SHP sprite: loop range, speed, team colour, zoom | Linux, Windows |
| `map-view` | Shows a map with the art of your installed game: terrain, trees, ore, bridges, buildings, vehicles, infantry, zoom | Linux, Windows |
| `vxl-thumb` | Thumbnails of `.vxl` files in file managers ([install](apps/vxl-thumb/README.md)) | Linux |
| `shp-thumb` | Thumbnails of `.shp` files in file managers ([install](apps/shp-thumb/README.md)) | Linux |

The Windows builds of `vxl-view` and `shp-view` have been tried under Wine only, that of
`map-view` not at all. Reports are welcome.

No game files are included: bring your own.

## Installing

On Linux (x86_64), this installs the newest release, thumbnailers included, into `~/.local`:

```sh
curl -fsSL https://raw.githubusercontent.com/Apache02/iso-rts-tools/main/install.sh | sh
```

For Windows, download the archive from the
[releases](https://github.com/Apache02/iso-rts-tools/releases).

## Using the viewers

Drop a file on the open window, pass it on the command line, or (on Windows) drop it on
the program itself:

```sh
vxl-view model.vxl [--palette unit.pal]
shp-view sprite.shp [--palette unit.pal]
map-view map.yrm [--game-dir "/path/to/the game"]
```

A palette is a binary `.pal` of 768 bytes, or text with 256 lines of `#rrggbb`. Without
`--palette`, `vxl-view` uses the palette inside the model, and both fall back to a
built-in one.

Dropping a file on the window does not work under Wayland yet; pass it on the command
line there.

In `map-view`, the arrow keys or dragging with the middle button move the map. With the right
button held the view scrolls towards the pointer, as in the game. The wheel zooms, out to a
quarter of the game's size. The whole map is shown, with a red border around the area the
game is played in. The panel names what stands on the cell under the pointer, and
switches on a grid and the numbers of the cells; on a map shown smaller only every second or
fourth cell each way has its number. Numbered discs mark the map's waypoints: white
ones where the players start, yellow ones the rest. The minimap below outlines what the window
shows; press or drag on it to look elsewhere. It opens `.map`, `.mpr` and `.yrm` files, and the
packed `.mmx` and `.yro`.

### The game's files

`map-view` reads the tiles, pictures and rules from the archives of an installed Red Alert 2,
with or without Yuri's Revenge. It only reads them. The game's folder, the one with `ra2.mix`,
comes from the first of these that names one:

1. `--game-dir`;
2. `VERA.INI` in the working directory;
3. `VERA.INI` in the settings folder of vera20k: `~/.local/share/VERA20k` on Linux
   (`$XDG_DATA_HOME/VERA20k` if that is set), `%LOCALAPPDATA%\VERA20k` on Windows.

In `VERA.INI` it is this key:

```ini
[Paths]
GameDir=/home/me/games/ra2
```

## Building

A recent stable Rust toolchain (edition 2024) and a GPU supported by
[wgpu](https://github.com/gfx-rs/wgpu):

```sh
cargo build --release
```

## Licence

[GPL-3.0-or-later](LICENSE).

The voxel normal tables come from
[WorldAlteringEditor](https://github.com/CnCNet/WorldAlteringEditor) by the CnCNet
contributors (GPL-3.0).

These tools began as part of the iso-rts-engine project.

This project is not affiliated with, endorsed by, or sponsored by Electronic Arts. Command &
Conquer, Red Alert and Tiberian Sun are trademarks or registered trademarks of Electronic Arts
Inc. These names are used only to describe the formats the tools read.
