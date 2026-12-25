use rmgr_analysis::recovery::{classify, RecoveryInput};
use serde_json::Value;

use crate::support::{check_calls, json};

#[test]
fn recovery_heuristics() {
    // The primitives, Pikachu's search and single moves are checked by the unit tests
    // beside them.
    let skipped = [
        "applyFriction",
        "applyGravity",
        "clampAirVelX",
        "evaluatePhase",
        "firstCrossingFrame",
        "linkSimulateUpB",
        "outcomeThisFrame",
        "pikaTryActivation",
        "samusSimulateScrewAttack",
        "vxAtFrame",
        "vyAtFrame",
        "xAtFrame",
        "yAtFrame",
        // Only the TypeScript tests use it, as a reference.
        "dkRecoveryOutcomesFrameStepped",
        "pikachuRecoveryOutcomes",
        // Profiling is not ported.
        "startClassifyProfiling",
    ];
    check_calls("recoveryHeuristics", &skipped, |call| {
        if call.name != "classify" {
            return None;
        }
        let verdict = classify(&RecoveryInput {
            character_id: call.int(0) as u8,
            x: call.num(1),
            y: call.num(2),
            vx: call.num(3),
            vy: call.num(4),
            jumps_remaining: call.int(5) as u8,
            action_state_id: call.int(6) as u16,
            facing_direction: call.int(7) as i32,
            platforms: call.arg(8).and_then(Value::as_bool).unwrap_or(true),
        });
        Some(json(verdict))
    });
}
