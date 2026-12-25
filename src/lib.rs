#![forbid(unsafe_code)]
//! Game analysis for Smash 64 replays.

mod action_states;
mod aerial_landings;
mod analysis_version;
mod angel_invincibility;
mod attack_log;
mod attacks;
mod bomb_events;
mod character_meta;
mod character_sizes;
mod character_specials;
mod classified_situations;
mod combine_stats;
mod combo_meter;
mod combos;
mod controller_input;
mod desync_heuristic;
mod di;
mod edge_guard;
mod edge_guard_situations;
mod egg_events;
#[allow(dead_code)] // until every module is ported
mod game;
mod game_stats;
mod held_items;
#[allow(dead_code, unused_imports)] // until every module is ported
mod js;
mod ledge_grab;
mod ledge_grab_range;
mod ledge_trap;
mod match_details;
mod match_end;
mod match_format;
#[allow(dead_code)] // until its callers are ported
mod match_timeline;
mod micro_stats;
mod neutral_heatmap;
mod neutral_hits;
mod neutral_moves;
mod play_by_play;
mod position;
mod quick_attack;
mod recovery_heuristics;
mod recovery_verdicts;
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

pub use action_states::DeathDirection;
pub use aerial_landings::{AerialLanding, AerialLandingOutcome, AerialMoveId};
pub use analysis_version::ANALYSIS_VERSION;
pub use attack_log::{
    attack_distribution, AdvantageAtStart, Attack, AttackCounts, AttackDistribution, AttackMoveId,
    AttackResult, AttackRole, FinishKind,
};
pub use classified_situations::SituationCategory;
pub use combine_stats::{
    combine_stats, compute_rates, compute_reason_differentials, merge_stats, CombinedAttacks,
    CombinedStats, DerivedRates, GameToCombine, ReasonDifferential,
};
pub use combo_meter::improve_combo_meter;
pub use desync_heuristic::DesyncSignal;
pub use di::{DiCardinalDirection, DiRelativeDirection};
pub use game::Game;
pub use game_stats::{
    Counters, KillComboSummary, OpeningMoveCounts, OpeningReasonCounts, RawCounters, StageCounters,
    ZCancelCounters,
};
pub use match_details::{describe_match, MatchDetails, MatchPlayer};
pub use match_format::{format_for, MatchFormat, RomRegion, Rules};
pub use match_timeline::AdvantageSpan;
pub use micro_stats::{MicroStatCounts, MicroStatId};
pub use neutral_hits::{NeutralInteractionOutcome, NeutralOpeningReason, NeutralOpeningZone};
pub use neutral_moves::NeutralMoveId;
pub use play_by_play::{
    analyze_match, AerialLandingPlay, AnalysisPart, AnalyzeOptions, ComboGapPlay, ComboGapSource,
    ComboPlay, DesyncResult, EdgeGuardOutcome, EdgeGuardPlay, FighterSupport, HitDiPlay,
    LedgeTrapOutcome, LedgeTrapPlay, MatchAnalysis, MatchSupport, NeutralHitPlay, PartSupport,
    PlayEvent, PlayEventKind, PortStats, StockFinisher, StockLossPlay, UnsupportedReason,
};
pub use position::{get_stage_position, is_in_recovery_position, is_recovering, StagePosition};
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
