use rmgr::PortIndex;
use rmgr_analysis::drawing::extract_all_quick_attack_paths;
use rmgr_analysis::Game;
use serde_json::Value;

use crate::support::{check_calls, json};

#[test]
fn quick_attack_calls() {
    check_calls("quickAttack", &[], |call| {
        let recovery_only = call.arg(2).and_then(Value::as_bool).unwrap_or(true);
        Some(match call.name.as_str() {
            "extractAllQuickAttackPaths" => json(extract_all_quick_attack_paths(
                &Game::new(call.replay(0)),
                call.int(1) as PortIndex,
                recovery_only,
            )),
            _ => return None,
        })
    });
}
