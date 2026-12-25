#![forbid(unsafe_code)]
//! Game analysis for Smash 64 replays.

mod analysis_version;
mod combo_meter;
mod desync_heuristic;
mod edge_guard;
#[allow(dead_code)] // until every module is ported
mod game;
#[allow(dead_code, unused_imports)] // until every module is ported
mod js;
mod match_details;
#[allow(dead_code)] // until every module is ported
mod match_end;
mod match_format;
#[allow(dead_code)] // until its callers are ported
mod neutral_moves;
mod recovery_heuristics;
mod stage_data;
mod stage_geometry;
mod stage_surfaces;
#[cfg(all(test, feature = "serde"))]
#[allow(dead_code)]
#[path = "../tests/conformance/support.rs"]
mod test_support;

pub mod detectors;
pub mod drawing;
pub mod recovery;

pub use analysis_version::ANALYSIS_VERSION;
pub use combo_meter::improve_combo_meter;
pub use desync_heuristic::DesyncSignal;
pub use game::Game;
pub use match_details::{describe_match, MatchDetails, MatchPlayer};
pub use match_format::{format_for, MatchFormat, RomRegion, Rules};
pub use neutral_moves::NeutralMoveId;
pub use recovery_heuristics::RecoveryVerdict;
pub use stage_data::{stage_data_name, STAGE_IDS};
pub use stage_geometry::{
    stage_blast_zone, supports_neutral_analysis, BlastZoneSpec, LedgePoint, LedgeSide, StageVertex,
    SurfaceKind,
};
pub use stage_surfaces::{
    distance_to_blast_zone, distance_to_ledge, get_ledges, get_surfaces, surface_below,
    BlastZoneDistance, BlastZoneSide, LedgeDistance, StageSurface, SurfacePoint,
};
