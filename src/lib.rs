#![forbid(unsafe_code)]
//! Game analysis for Smash 64 replays.

mod action_states;
mod analysis_version;
mod attacks;
mod character_sizes;
mod character_specials;
mod combo_meter;
mod controller_input;
mod game;
#[allow(dead_code, unused_imports)] // until every module is ported
mod js;
mod ledge_grab_range;
mod match_details;
#[allow(dead_code)] // until every module is ported
mod match_end;
mod match_format;
mod stage_data;
mod stage_geometry;
mod stage_surfaces;

pub mod detectors;
pub mod drawing;

pub use action_states::DeathDirection;
pub use analysis_version::ANALYSIS_VERSION;
pub use combo_meter::improve_combo_meter;
pub use game::Game;
pub use match_details::{describe_match, MatchDetails, MatchPlayer};
pub use match_format::{format_for, MatchFormat, RomRegion, Rules};
pub use stage_data::{stage_data_name, STAGE_IDS};
pub use stage_geometry::{
    stage_blast_zone, supports_neutral_analysis, BlastZoneSpec, LedgePoint, LedgeSide, StageVertex,
    SurfaceKind,
};
pub use stage_surfaces::{
    distance_to_blast_zone, distance_to_ledge, get_ledges, get_surfaces, surface_below,
    BlastZoneDistance, BlastZoneSide, LedgeDistance, StageSurface, SurfacePoint,
};
