use rmgr_analysis::detectors::{compute_raw_counters_for_port, create_empty_counters};
use rmgr_analysis::Game;

use crate::support::{check_calls, json};

#[test]
fn game_stats() {
    check_calls("gameStats", &[], |call| {
        Some(match call.name.as_str() {
            "computeRawCountersForPort" => json(compute_raw_counters_for_port(
                &Game::new(call.replay(0)),
                call.int(1) as u8,
            )),
            "createEmptyCounters" => json(create_empty_counters()),
            _ => return None,
        })
    });
}
