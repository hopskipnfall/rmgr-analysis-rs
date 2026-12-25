use rmgr_analysis::recovery::{classify, RecoveryInput};
use serde_json::Value;

use crate::support::{check_calls, json};

/// The character ids whose searches are ported, each NA then JP.
const PORTED: &[i64] = &[
    0x06, 0x31, // Yoshi
    0x0a, 0x2e, // Jigglypuff
    0x05, 0x27, // Link
    0x03, 0x24, // Samus
    0x02, 0x2c, // Donkey Kong
    0x01, 0x29, // Fox
    0x09, 0x32, // Pikachu
    0x07, 0x28, // Captain Falcon
    0x08, 0x30, // Kirby
    0x00, 0x2a, // Mario
    0x04, 0x2b, // Luigi
];

#[test]
fn recovery_heuristics() {
    // The primitives and Pikachu's search are checked by the unit tests beside them.
    let skipped = [
        "applyFriction",
        "applyGravity",
        "clampAirVelX",
        "evaluatePhase",
        "firstCrossingFrame",
        "outcomeThisFrame",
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
        // What is out of scope is decided for every fighter; verdicts only for the ported ones.
        if !PORTED.contains(&call.int(0)) && !call.result.is_null() && verdict.is_some() {
            return Some(call.result.clone());
        }
        Some(json(verdict))
    });
}
