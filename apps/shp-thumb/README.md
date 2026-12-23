# shp-thumb

Thumbnails of SHP sprites for file managers that follow the freedesktop thumbnailer
specification, such as Nemo. It draws the first frame that has pixels into a PNG.

```
shp-thumb <input.shp> <output.png> [size] [--palette <file>]
```

## Palette

SHP files carry no palette. The thumbnail uses `--palette <file>` when given: a binary
`.pal` of 768 bytes, or text with 256 lines of `#rrggbb`. Otherwise it uses the palette
built into the program, the array in `crates/palette/src/builtin.rs`, shared with
`vxl-thumb`, `shp-view` and `vxl-view`.

With the built-in palette the thumbnailer reads no file other than the sprite, which
matters where thumbnailers run in a sandbox.

## Installing for the current user

Run these from the repository root, or from the unpacked release archive. In the archive the
program is already built: skip the first command and install `shp-thumb` instead of
`target/release/shp-thumb`.

```
cargo build --release -p shp-thumb
install -Dm755 target/release/shp-thumb ~/.local/bin/shp-thumb
install -Dm644 apps/shp-thumb/share/mime/packages/shp-sprite.xml ~/.local/share/mime/packages/shp-sprite.xml
install -Dm644 apps/shp-thumb/share/thumbnailers/shp-thumb.thumbnailer ~/.local/share/thumbnailers/shp-thumb.thumbnailer
update-mime-database ~/.local/share/mime
```

`~/.local/bin` must be on the `PATH` the file manager sees. Thumbnails already cached as
failed are not retried, so clear them and restart the file manager:

```
rm -rf ~/.cache/thumbnails/fail
nemo -q
```

`*.shp` is also the extension of ESRI shapefiles. Where a type for those is installed,
it may win the extension; `shp-thumb` then never sees the file, and if it does see one
it refuses it as not a sprite.
