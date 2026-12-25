use rmgr_analysis::drawing::{extract_egg_explosions, is_egg_throw_object};

use crate::support::{check_calls, json};

#[test]
fn egg_events_calls() {
    check_calls("eggEvents", &[], |call| {
        Some(match call.name.as_str() {
            "extractEggExplosions" => json(extract_egg_explosions(call.replay(0))),
            "isEggThrowObject" => json(is_egg_throw_object(call.int(0) as u8, call.int(1) as i32)),
            _ => return None,
        })
    });
}
