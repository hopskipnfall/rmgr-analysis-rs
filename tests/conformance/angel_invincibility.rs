use rmgr::PortIndex;
use rmgr_analysis::detectors::{
    compute_angel_invincibility_events, compute_angel_invincibility_stats, AngelInvincibilityEvent,
};
use rmgr_analysis::Game;

use crate::support::{check_calls, from_json, json};

#[test]
fn angel_invincibility_calls() {
    check_calls("angelInvincibility", &[], |call| {
        Some(match call.name.as_str() {
            "computeAngelInvincibilityEvents" => json(compute_angel_invincibility_events(
                &Game::new(call.replay(0)),
            )),
            "computeAngelInvincibilityStats" => {
                let events: Vec<AngelInvincibilityEvent> = from_json(&call.args[0]);
                json(compute_angel_invincibility_stats(
                    &events,
                    call.int(1) as PortIndex,
                ))
            }
            _ => return None,
        })
    });
}
