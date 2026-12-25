#![forbid(unsafe_code)]
//! Game analysis for Smash 64 replays.

mod combo_meter;
#[allow(dead_code)] // until every module is ported
mod game;
#[allow(dead_code, unused_imports)] // until every module is ported
mod js;
pub mod recovery;
mod recovery_heuristics;

pub use combo_meter::improve_combo_meter;
pub use game::Game;
pub use recovery_heuristics::RecoveryVerdict;
