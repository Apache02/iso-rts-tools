# map-view, stage 3: packed maps and a minimap

Follows [the design of map-view](2026-12-23-map-view-design.md), whose approach, goals and limits
stand. After this stage map-view is complete.

## Packed maps

An `.mmx` or `.yro` is an archive of two files, a map and a `.pkt` that lists it for the game's
menu. All 53 in the owner's folder are so. Names are not stored, and `amazon.mmx` does not name its
map after itself, so the map is the entry that has a section `[IsoMapPack5]`. Every entry is
looked at, in the order of its id; the first map counts.

- An archive that cannot be read, or without a map in it, is an error naming the file.
- The limit on the size of a map file holds for the archive.
- None of the maps has a `Name=`, so the panel shows the file's name. The game's own names are
  strings of its interface (`Description=NAME:WEEK76`), which map-view does not read.

## Minimap

At the bottom of the panel, as wide as the panel, at most half its height. It shows the whole map
at level 0, as the engine's does: a cell `(x, y)` takes two pixels side by side, at column `x - y`
and row `x + y`.

What a cell shows, each over the one before:

1. its tile's two radar colours, or the plain colour it is drawn with when it has no picture;
2. its terrain object's `RadarColor=`;
3. its overlay's `RadarColor=`;
4. its building's owner's colour, over the whole foundation;
5. the colour of the owner of a vehicle, an aircraft or a soldier on it.

`RadarInvisible=yes` leaves a type out, and so does `InvisibleInGame=yes`. The minimap does not
follow the checkboxes: it shows the map, they choose what is in the way of looking at it.

The playable area has the same red border as in the view, and what the window shows is outlined in
white. Pressing or dragging with the left button moves the view there.

## Parts

| Part | Change |
|---|---|
| `crates/mix` | The ids of an archive's entries, and reading by id |
| `crates/game-files` | `Types::radar_colour`, `Types::is_on_radar` |
| `apps/map-view/src/load.rs` | Finds the map in an archive |
| `apps/map-view/src/minimap.rs` | The image, made with the map outside the window's thread, and its widget |
| `apps/map-view/src/scene.rs` | What the window shows, and looking at a point |
