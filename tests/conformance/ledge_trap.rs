use rmgr_analysis::detectors::{
    compute_ledge_trap_events, compute_ledge_trap_stats, LedgeTrapEvent,
};
use rmgr_analysis::Game;

use crate::support::{check_calls, from_json, json};

#[test]
fn ledge_trap() {
    // Not public: see the unit tests of the module.
    let skipped = ["buildRecoveryMap", "buildLedgeMap"];
    check_calls("ledgeTrap", &skipped, |call| {
        Some(match call.name.as_str() {
            "computeLedgeTrapEvents" => json(compute_ledge_trap_events(&Game::new(call.replay(0)))),
            "computeLedgeTrapStats" => {
                let events: Vec<LedgeTrapEvent> = from_json(&call.args[0]);
                json(compute_ledge_trap_stats(&events, call.int(1) as u8))
            }
            _ => return None,
        })
    });
}
