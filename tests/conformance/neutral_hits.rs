use rmgr_analysis::detectors::{
    classify_neutral_opening, compute_neutral_hit_events, compute_neutral_hits_per_stock,
};
use rmgr_analysis::Game;

use crate::support::{check_calls, json};

#[test]
fn neutral_hits() {
    // Not public: see the unit tests of the module.
    let skipped = [
        "isActionableState",
        "isAttackActionState",
        "isJumpActionState",
    ];
    check_calls("neutralHits", &skipped, |call| {
        let game = Game::new(call.replay(0));
        Some(match call.name.as_str() {
            "classifyNeutralOpening" => json(classify_neutral_opening(
                &game,
                call.int(1) as usize,
                call.int(2) as u8,
                call.int(3) as u8,
            )),
            "computeNeutralHitEvents" => json(compute_neutral_hit_events(&game)),
            "computeNeutralHitsPerStock" => json(compute_neutral_hits_per_stock(&game)),
            _ => return None,
        })
    });
}
