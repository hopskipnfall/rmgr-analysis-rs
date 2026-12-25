//! Neutral openings: who got the first hit or grab, why, and what came of it.

mod events;
mod opening;
mod reading;
mod shield;
mod states;
mod stats;
mod types;

pub use events::{
    compute_neutral_hit_events, NEUTRAL_RESET_FRAMES, REVERSAL_MAX_ACTIONABLE_FRAMES,
};
pub use opening::classify_neutral_opening;
pub use stats::{compute_neutral_hits_per_stock, compute_neutral_hits_stats};
pub use types::{
    NeutralHitEvent, NeutralHitsStats, NeutralInteractionOutcome, NeutralOpeningClassification,
    NeutralOpeningReason, NeutralOpeningZone, VictimSpot,
};
