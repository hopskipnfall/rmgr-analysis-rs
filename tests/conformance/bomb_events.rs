use rmgr_analysis::drawing::{
    extract_bomb_explosions, extract_samus_bomb_explosions, is_bomb_object, is_samus_bomb_object,
};

use crate::support::{check_calls, json};

#[test]
fn bomb_events_calls() {
    check_calls("bombEvents", &[], |call| {
        let object = || (call.int(0) as u8, call.int(1) as i32);
        Some(match call.name.as_str() {
            "extractBombExplosions" => json(extract_bomb_explosions(call.replay(0))),
            "extractSamusBombExplosions" => json(extract_samus_bomb_explosions(call.replay(0))),
            "isBombObject" => json(is_bomb_object(object().0, object().1)),
            "isSamusBombObject" => json(is_samus_bomb_object(object().0, object().1)),
            _ => return None,
        })
    });
}
