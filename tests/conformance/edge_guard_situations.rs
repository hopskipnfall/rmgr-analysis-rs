use rmgr::PortIndex;
use rmgr_analysis::detectors::find_edge_guard_situations;
use rmgr_analysis::Game;

use crate::support::{check_calls, json};

#[test]
fn edge_guard_situations() {
    check_calls("edgeGuardSituations", &[], |call| {
        Some(match call.name.as_str() {
            "findEdgeGuardSituations" => json(find_edge_guard_situations(
                &Game::new(call.replay(0)),
                call.int(1) as PortIndex,
                call.int(2) as PortIndex,
            )),
            _ => return None,
        })
    });
}
