//! Map viewer: loads a map and the installed game's art, places them and draws them in a window.

mod app;
mod artist;
mod buildings;
mod camera;
mod infantry;
mod labels;
mod load;
mod minimap;
mod objects;
mod panel;
mod scene;
#[cfg(test)]
mod test_game;
mod tiles;
mod units;
mod vehicles;
mod voxels;
mod waypoints;
mod worker;

pub use app::run;
pub use load::{Ground, LoadedMap, Loader};
pub use objects::ObjectSprites;
pub use tiles::TileLibrary;
pub use units::UnitSprites;
