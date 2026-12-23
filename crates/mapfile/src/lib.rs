//! Reads the terrain of original map files and the tile-set colours of a theater.

mod iso;
pub mod lcw;
pub mod lzo;
mod objects;
mod overlays;
#[cfg(feature = "test-util")]
pub mod test_util;
mod tiles;

pub use iso::{IsoCell, MapError, MapFile};
pub use objects::{FULL_HEALTH, Infantry, LAST_SUB_CELL, Structure, TerrainObject, Unit, Waypoint};
pub use overlays::{NO_OVERLAY, OVERLAY_GRID, Overlay};
pub use tiles::{FALLBACK_COLOUR, LEVEL_SHADE, TileSets, cell_colour};
