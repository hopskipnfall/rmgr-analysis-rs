//! Single detectors, for running one by itself.

pub use crate::desync_heuristic::{
    assess_desync, can_assess_desync, is_vanilla_smash64, DesyncAssessment, DesyncSignal,
    DesyncVerdict, DESYNC_MIN_FRAMES,
};
pub use crate::edge_guard::{
    compute_edge_guard_events, compute_edge_guard_stats, is_hitstun_state, EdgeGuardEvent,
    EdgeGuardEventKind, EdgeGuardStats,
};
pub use crate::match_format::{
    format_for, recorded_rules, replay_format, rom_region, MatchFormat, RomRegion, Rules,
};
pub use crate::neutral_moves::{
    classify_action_state_to_move, is_missed_z_cancel_state, missed_z_cancel_aerial_move,
    NeutralMoveId,
};
