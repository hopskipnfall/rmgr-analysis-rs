#![forbid(unsafe_code)]
//! Game analysis for Smash 64 replays.

mod combo_meter;
mod game;
#[allow(dead_code)] // until every module is ported
mod js;

pub use combo_meter::improve_combo_meter;
pub use game::Game;
