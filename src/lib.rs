#![forbid(unsafe_code)]
//! Game analysis for Smash 64 replays.

mod combo_meter;
mod game;
#[allow(dead_code, unused_imports)] // until every module is ported
mod js;
mod stage_data;
mod stage_geometry;

pub mod drawing;

pub use combo_meter::improve_combo_meter;
pub use game::Game;
pub use stage_data::{stage_data_name, STAGE_IDS};
pub use stage_geometry::{
    stage_blast_zone, supports_neutral_analysis, BlastZoneSpec, LedgePoint, LedgeSide, StageVertex,
};
