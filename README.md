# iso-rts-tools

Viewers and thumbnailers for VXL voxel models and SHP sprites, the formats used by
Tiberian Sun, Red Alert 2 and their mods.

| Program | What it does | Platforms |
|---|---|---|
| `vxl-view` | Shows a VXL model: rotate, facings, sections, light, team colour, zoom | Linux, Windows |
| `shp-view` | Plays the frames of an SHP sprite: loop range, speed, team colour, zoom | Linux, Windows |
| `vxl-thumb` | Thumbnails of `.vxl` files in file managers ([install](apps/vxl-thumb/README.md)) | Linux |
| `shp-thumb` | Thumbnails of `.shp` files in file managers ([install](apps/shp-thumb/README.md)) | Linux |

The Windows builds have been tried under Wine only. Reports are welcome.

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
```

A palette is a binary `.pal` of 768 bytes, or text with 256 lines of `#rrggbb`. Without
`--palette`, `vxl-view` uses the palette inside the model, and both fall back to a
built-in one.

Dropping a file on the window does not work under Wayland yet; pass it on the command
line there.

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
