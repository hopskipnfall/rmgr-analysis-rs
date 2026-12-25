use rmgr_analysis::detectors::{
    compute_combo_escape_gaps, compute_combos, compute_kill_combos, compute_roll_escape_gaps,
    count_attacks, join_combos_across_gaps, Combo, ComboEscapeGap, COMBO_GAP_MAX_FRAMES,
};
use rmgr_analysis::Game;

use crate::support::{check_calls, from_json, json};

#[test]
fn combos() {
    // Not public: see the unit tests of the module.
    let skipped = ["isActionableInComboGap", "itemVanished"];
    check_calls("combos", &skipped, |call| {
        let gap = |arg| call.opt_int(arg).map_or(COMBO_GAP_MAX_FRAMES, |n| n as u32);
        Some(match call.name.as_str() {
            "computeKillCombos" => json(compute_kill_combos(&Game::new(call.replay(0)))),
            "computeCombos" => {
                let min_hits = call.opt_int(1).map_or(1, |n| n as u32);
                json(compute_combos(&Game::new(call.replay(0)), min_hits))
            }
            "joinCombosAcrossGaps" => {
                let combos: Vec<Combo> = from_json(&call.args[0]);
                json(join_combos_across_gaps(&combos, gap(1)))
            }
            "computeComboEscapeGaps" => json(compute_combo_escape_gaps(
                &Game::new(call.replay(0)),
                gap(1),
            )),
            "computeRollEscapeGaps" => {
                let existing: Option<Vec<ComboEscapeGap>> = call.arg(2).map(from_json);
                json(compute_roll_escape_gaps(
                    &Game::new(call.replay(0)),
                    gap(1),
                    existing.as_deref(),
                ))
            }
            "countAttacks" => json(count_attacks(
                &Game::new(call.replay(0)),
                call.int(1) as u8,
                call.int(2) as u8,
                call.int(3).max(0) as usize,
                call.int(4) as usize,
            )),
            _ => return None,
        })
    });
}
