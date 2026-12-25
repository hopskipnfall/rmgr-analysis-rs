use std::borrow::Cow;
use std::sync::OnceLock;

use rmgr::{FramePortData, PortIndex, Replay, StateFrame};

use crate::aerial_landings::AerialLanding;
use crate::attack_log::Attack;
use crate::classified_situations::ClassifiedSituation;
use crate::combo_meter::improve_combo_meter;
use crate::combos::Combo;
use crate::edge_guard::EdgeGuardEvent;
use crate::ledge_trap::LedgeTrapEvent;
use crate::neutral_hits::NeutralHitEvent;
use crate::position::Recoveries;
use crate::recovery_verdicts::VerdictSpan;

/// One recorded match, ready to be analysed.
///
/// Every detector takes one. It holds the replay with the improved combo meter, and remembers the
/// results that several detectors build on, so make one per replay and pass it around.
#[derive(Debug)]
pub struct Game<'a> {
    replay: Cow<'a, Replay>,
    pub(crate) aerial_landings: OnceLock<Vec<AerialLanding>>,
    pub(crate) attacks: OnceLock<Vec<Attack>>,
    pub(crate) edge_guard_events: OnceLock<Vec<EdgeGuardEvent>>,
    pub(crate) ledge_trap_events: OnceLock<Vec<LedgeTrapEvent>>,
    pub(crate) verdict_spans: OnceLock<Vec<VerdictSpan>>,
    pub(crate) classified_situations: OnceLock<Vec<ClassifiedSituation>>,
    pub(crate) recoveries: OnceLock<Option<Recoveries>>,
    pub(crate) combos: OnceLock<Vec<Combo>>,
    pub(crate) kill_combos: OnceLock<Vec<Combo>>,
    pub(crate) neutral_hit_events: OnceLock<Vec<NeutralHitEvent>>,
}

#[allow(dead_code)] // until every module is ported
impl<'a> Game<'a> {
    #[must_use]
    pub fn new(replay: &'a Replay) -> Self {
        Self {
            replay: improve_combo_meter(replay),
            aerial_landings: OnceLock::new(),
            attacks: OnceLock::new(),
            edge_guard_events: OnceLock::new(),
            ledge_trap_events: OnceLock::new(),
            verdict_spans: OnceLock::new(),
            classified_situations: OnceLock::new(),
            recoveries: OnceLock::new(),
            combos: OnceLock::new(),
            kill_combos: OnceLock::new(),
            neutral_hit_events: OnceLock::new(),
        }
    }

    /// The replay, with combos counted the Smash Remix way whichever game it was played on.
    #[must_use]
    pub fn replay(&self) -> &Replay {
        &self.replay
    }

    /// `None` if there is no such frame, or the port has no data on it.
    #[allow(dead_code)] // until every module is ported
    pub(crate) fn port_data(&self, frame_index: usize, port: PortIndex) -> Option<&FramePortData> {
        self.replay.frames.get(frame_index)?.port(port)
    }

    /// The same for the fighter's state.
    #[allow(dead_code)] // until every module is ported
    pub(crate) fn state(&self, frame_index: usize, port: PortIndex) -> Option<&StateFrame> {
        self.port_data(frame_index, port)?.state.as_ref()
    }
}
