#![forbid(unsafe_code)]
//! Game analysis for Smash 64 replays.

mod combo_meter;
mod desync_heuristic;
mod game;
#[allow(dead_code, unused_imports)] // until every module is ported
mod js;
#[allow(dead_code)] // until its callers are ported
mod neutral_moves;
#[cfg(all(test, feature = "serde"))]
#[allow(dead_code)]
#[path = "../tests/conformance/support.rs"]
mod test_support;

pub use combo_meter::improve_combo_meter;
pub use desync_heuristic::DesyncSignal;
pub use game::Game;
pub use neutral_moves::NeutralMoveId;

/// Single detectors, for running one by itself.
pub mod detectors {
    pub use crate::desync_heuristic::{
        assess_desync, can_assess_desync, is_vanilla_smash64, DesyncAssessment, DesyncSignal,
        DesyncVerdict, DESYNC_MIN_FRAMES,
    };
    pub use crate::neutral_moves::{
        classify_action_state_to_move, is_missed_z_cancel_state, missed_z_cancel_aerial_move,
        NeutralMoveId,
    };
}
