use rmgr_analysis::detectors::compute_micro_stats;

use crate::support::{check_calls, json};

#[test]
fn micro_stats() {
    check_calls("microStats", &[], |call| {
        Some(match call.name.as_str() {
            "computeMicroStats" => json(compute_micro_stats(call.replay(0), call.int(1) as u8)),
            _ => return None,
        })
    });
}
