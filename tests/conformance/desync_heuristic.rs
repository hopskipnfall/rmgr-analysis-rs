use rmgr_analysis::detectors::{assess_desync, can_assess_desync, is_vanilla_smash64};

use crate::support::{check_calls, json};

#[test]
fn desync_heuristic() {
    // Not public: see the unit tests of the module.
    check_calls("desyncHeuristic", &["analyseDesync"], |call| {
        Some(match call.name.as_str() {
            "assessDesync" => json(assess_desync(call.replay(0))),
            "canAssessDesync" => json(can_assess_desync(call.replay(0))),
            "isVanillaSmash64" => json(is_vanilla_smash64(call.replay(0))),
            _ => return None,
        })
    });
}
