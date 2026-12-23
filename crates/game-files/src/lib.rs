//! The files of an installed Red Alert 2 / Yuri's Revenge: where the game is, and what its
//! archives hold.

mod game;
mod locate;
#[cfg(feature = "test-util")]
pub mod test_util;
mod theater;
mod theaters;
mod types;
mod units;

pub use game::{Files, Game, GameError};
pub use locate::{LocateError, Places, locate};
pub use theater::{PaletteKind, Theater};
pub use theaters::{TheaterKind, theater_kind};
pub use types::{Placing, Types};
pub use units::{Building, Layer, Look, Model, Picture, Standing, Still, Turret};
