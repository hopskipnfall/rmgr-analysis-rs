//! Ness: a double jump moved by its animation, then PK Thunder into himself. A constructive
//! search looks for a way back; an interval upper bound proves that there is none.

mod jibaku;
mod pk_thunder1;
mod search;
mod tables;
mod upper_bound;

pub use pk_thunder1::ness_pkt1_hits_dream_land;

use super::common::{Motion, Outcome};
use super::RecoveryVerdict;
use pk_thunder1::Hold;
use tables::{PKT_END_DELAY_JP, PKT_END_DELAY_US};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Fast,
    FastFine,
    Dense,
    UpperBound,
}

/// What the passes have reached so far.
#[derive(Debug, Clone, Copy)]
struct Tally {
    stage: bool,
    ledge: bool,
    /// Whether a ledge grab counts only when facing the stage. The upper bound counts them all.
    require_legal: bool,
    /// Whether the ledge alone ends the search.
    done_on_ledge: bool,
}

impl Tally {
    fn new(require_legal: bool) -> Self {
        Self {
            stage: false,
            ledge: false,
            require_legal,
            done_on_ledge: false,
        }
    }

    fn record(&mut self, outcome: Outcome, ledge_legal: bool) {
        self.stage |= outcome.reaches_stage();
        self.ledge |= outcome.reaches_ledge() && (ledge_legal || !self.require_legal);
    }

    fn done(&self) -> bool {
        self.stage || (self.done_on_ledge && self.ledge)
    }
}

struct Search {
    facing: i32,
    end_delay: usize,
    /// False without Dream Land's pass-through platforms.
    platforms: bool,
    mode: Mode,
    tally: Tally,
    hold: Hold,
}

pub(super) fn recovery_verdict(
    start: Motion,
    jumps: u8,
    facing_direction: i32,
    jp: bool,
    platforms: bool,
) -> RecoveryVerdict {
    let mut search = Search {
        facing: facing_direction,
        end_delay: if jp {
            PKT_END_DELAY_JP
        } else {
            PKT_END_DELAY_US
        },
        platforms,
        mode: Mode::Fast,
        tally: Tally::new(true),
        hold: Hold::new(),
    };

    // A coarse witness search, then 1-frame timing with the same templates. Neither proves death.
    for mode in [Mode::Fast, Mode::FastFine] {
        search.run_pass(mode, start, jumps);
        if search.tally.stage {
            return RecoveryVerdict::ReachesStage;
        }
    }
    let mut constructive = search.tally;

    search.tally = Tally::new(false);
    search.run_pass(Mode::UpperBound, start, jumps);
    let bound = search.tally;
    if !bound.stage && !bound.ledge {
        return RecoveryVerdict::Dead;
    }
    if !bound.stage && constructive.ledge {
        return RecoveryVerdict::DeadIfLedgeOccupied;
    }

    // A dense search of real stick paths settles the borderline cases.
    constructive.done_on_ledge = !bound.stage;
    search.tally = constructive;
    search.run_pass(Mode::Dense, start, jumps);

    if search.tally.stage {
        RecoveryVerdict::ReachesStage
    } else if !bound.stage && search.tally.ledge {
        RecoveryVerdict::DeadIfLedgeOccupied
    } else {
        RecoveryVerdict::NotImplemented
    }
}
