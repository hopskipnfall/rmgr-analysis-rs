use std::collections::BTreeSet;

use rmgr_analysis::detectors::{
    compute_edge_guard_events, compute_edge_guard_stats, EdgeGuardEvent,
};
use rmgr_analysis::drawing::recovery_zone_boundary;
use rmgr_analysis::Game;

use crate::support::{check_calls, from_json, json};

#[test]
fn edge_guard() {
    // Not public: see the unit tests of the module.
    let skipped = ["isOutsideZone", "isOutsideDiagonalZone"];
    check_calls("edgeGuard", &skipped, |call| {
        Some(match call.name.as_str() {
            "computeEdgeGuardEvents" => json(compute_edge_guard_events(&Game::new(call.replay(0)))),
            "computeEdgeGuardStats" => {
                let events: Vec<EdgeGuardEvent> = from_json(&call.args[0]);
                let excluded: Option<BTreeSet<usize>> = call
                    .arg(2)
                    .map(|set| from_json(set.get("$set").unwrap_or(set)));
                json(compute_edge_guard_stats(
                    &events,
                    call.int(1) as u8,
                    excluded.as_ref(),
                ))
            }
            "recoveryZoneBoundary" => {
                json(recovery_zone_boundary(call.opt_int(0).map(|id| id as u8)))
            }
            _ => return None,
        })
    });
}
