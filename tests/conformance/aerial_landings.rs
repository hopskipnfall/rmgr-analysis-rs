use rmgr_analysis::detectors::{
    compute_aerial_landings, has_timed_z_cancel, supports_aerial_landings,
};
use rmgr_analysis::Game;

use crate::support::{check_calls, json};

#[test]
fn aerial_landings() {
    check_calls("aerialLandings", &[], |call| {
        Some(match call.name.as_str() {
            "computeAerialLandings" => json(compute_aerial_landings(&Game::new(call.replay(0)))),
            "supportsAerialLandings" => {
                json(supports_aerial_landings(call.replay(0), call.int(1) as u8))
            }
            "hasTimedZCancel" => json(has_timed_z_cancel(call.replay(0))),
            _ => return None,
        })
    });
}
