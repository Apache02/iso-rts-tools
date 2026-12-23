# map-view, stage 2: buildings, vehicles and infantry

Follows [the design of map-view](2026-12-23-map-view-design.md), whose approach, goals and limits
stand. This stage draws what a map places in `[Structures]`, `[Units]`, `[Aircraft]` and
`[Infantry]`, standing still, in its owners' colours.

The engine draws the same things from unit files ported by hand from the game's INI files. Here
the INI files are read directly, by the rules the engine's guides `structures.md`, `vehicles.md`
and `infantry.md` give for porting. The drawing is the engine's, without the simulation.

## What the owner's maps hold

292 maps: 35 831 buildings of 380 types, 3 510 vehicles of 67, 3 781 soldiers of 62 and 68
aircraft of 6. Nearly all belong to `Neutral`. Nobody stands on a bridge and no building has an
upgrade, so neither is drawn. 592 buildings are walls. About 3 000 are lamps, which the game
does not show (`InvisibleInGame=yes`).

## From INI to pictures

A type's art name is rules `Image=`, else its id. A type the rules do not have is a problem named
in the terminal; the game leaves it out as well.

**Buildings** (art section of the art name):

- A picture is a `NewTheater` one when its section says so, or its name starts with `CA`, `CT`,
  `GA`, `GT`, `NA`, `NT`, `YA` or `YT`: second letter replaced by the theater's, then by `G`, then
  unchanged. (`YAYARD` has no `NewTheater=`, and in most theaters only `ygyard.shp` exists.)
  `Theater=yes` gives it the theater's extension.
- The body is frame 0, or 1 below half health; the second half of its frames are shadows.
- `Foundation=WxH`, by default 1x1. `BibShape=` lies under the body.
- `TerrainPalette=yes` uses the tiles palette and no owner's colour; the rest the units palette
  and the owner's colour.
- Layers: `ActiveAnim`, `ActiveAnimTwo` to `Four`, `IdleAnim`, `IdleAnimTwo`, `SuperAnim`, each
  with `X`, `Y`, `YSort`, `ZAdjust` and `Damaged`. They show the frame their loop starts with. A layer
  is over the body when `YSort - ZAdjust` is 0 or more. Of the four fill lamps of a refinery
  (`Refinery=yes`) the first, empty, shows.
- `Turret=yes` with `TurretAnimIsVoxel=true`: the model `TurretAnim=` and its barrel, moved by
  `TurretAnimX`, `TurretAnimY`.
- `Wall=yes`: the frame follows the walls of the same type beside it and the health.

**Vehicles and aircraft:** `<art name>.vxl` with its `.hva`, for `Turret=yes` also
`<art name>tur` and `<art name>barl`, moved by art `TurretOffset=`. They lean on ramps unless
`IsTilter=no`; aircraft do not. `Voxel=no` types (the squid, the dolphin) are pictures with
`WalkFrames=` frames to each of eight facings.

**Infantry:** `<art name>.shp`, the frame of `Ready=` in the section `Sequence=` names, by facing.
Palette index 12 in the body is its shadow. Art `Remapable=` says whether it takes the owner's
colour.

**Owners' colours:** `[<house>] Color=` names an entry of `[Colors]`, hue, saturation and value
from 0 to 255. A map's own houses are found the same way, as its sections lie over the rules.
An owner without a colour is grey and a problem.

**Lighting** of voxel models is not in the INI files. The values are those tuned in the engine
(`data/lighting.yaml`).

## Parts

| Part | Change |
|---|---|
| `crates/voxel-bake` | Tilt on ramps, ground rows, map facings: the engine's version |
| `crates/mapfile` | `[Aircraft]` |
| `crates/game-files` | `units`: the types above, told by the rules and art |
| `apps/map-view` | `buildings`, `vehicles`, `infantry`, `voxels` from the engine; the panel |

## The program

Three more checkboxes: Buildings, Vehicles (aircraft too), Infantry. The cell under the pointer also names what
stands on it with its owner. A building counts on every cell of its foundation.

## Checks

- Unit tests of each rule with synthetic files, no game files and no GPU.
- Every type of the engine's unit files compared with what the INI files give here.
- All 292 maps load with both installations; pictures of one map per theater compared with the
  engine's.
