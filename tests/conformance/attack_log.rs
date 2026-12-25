use rmgr_analysis::detectors::{attack_distribution, compute_attacks, Attack};
use rmgr_analysis::Game;

use crate::support::{check_calls, from_json, json};

#[test]
fn attack_log() {
    check_calls("attackLog", &[], |call| {
        Some(match call.name.as_str() {
            "computeAttacks" => json(compute_attacks(&Game::new(call.replay(0)))),
            "attackDistribution" => {
                let attacks: Vec<Attack> = from_json(&call.args[0]);
                json(attack_distribution(&attacks, call.int(1) as u8))
            }
            _ => return None,
        })
    });
}
