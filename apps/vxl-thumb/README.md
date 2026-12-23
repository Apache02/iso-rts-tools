# vxl-thumb

Thumbnails of VXL voxel models for file managers that follow the freedesktop thumbnailer
specification, such as Nemo. It draws the model from the game camera, lit as `vxl-view`
lights it at start, into a PNG.

```
vxl-thumb <input.vxl> <output.png> [size] [--palette <file>] [--facing <0-31>]
```

## Palette

The thumbnail uses, in order:

1. `--palette <file>`: a binary `.pal` of 768 bytes, or text with 256 lines of `#rrggbb`;
2. the palette the model carries;
3. the palette built into the program, the array in
   `crates/palette/src/builtin.rs`, shared with `shp-thumb`, `shp-view` and `vxl-view`.

A model carries no palette when its header counts none, or when all 256 colours are the
same, as in models meant for an outside palette.

## Installing for the current user

Run these from the repository root, or from the unpacked release archive. In the archive the
program is already built: skip the first command and install `vxl-thumb` instead of
`target/release/vxl-thumb`.

```
cargo build --release -p vxl-thumb
install -Dm755 target/release/vxl-thumb ~/.local/bin/vxl-thumb
install -Dm644 apps/vxl-thumb/share/mime/packages/vxl-model.xml ~/.local/share/mime/packages/vxl-model.xml
install -Dm644 apps/vxl-thumb/share/thumbnailers/vxl-thumb.thumbnailer ~/.local/share/thumbnailers/vxl-thumb.thumbnailer
update-mime-database ~/.local/share/mime
```

`~/.local/bin` must be on the `PATH` the file manager sees. Thumbnails already cached as
failed are not retried, so clear them and restart the file manager:

```
rm -rf ~/.cache/thumbnails/fail
nemo -q
```
