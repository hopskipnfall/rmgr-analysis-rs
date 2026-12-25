use rmgr_analysis::detectors::{
    compute_aerial_landings, has_timed_z_cancel, supports_aerial_landings,
};
use rmgr_analysis::Game;
use serde_json::json;

use crate::support::{check_calls, check_events, fixture, fixture_names, json};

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

#[test]
fn aerial_landing_events() {
    for name in fixture_names() {
        let replay = fixture(&name);
        let events = compute_aerial_landings(&Game::new(&replay))
            .iter()
            .map(|landing| {
                let mut event = json(landing);
                event["kind"] = json!("aerial-landing");
                if let Some(event) = event.as_object_mut() {
                    let start = event.remove("frameIndex").unwrap_or_default();
                    event.insert("startFrameIndex".into(), start);
                }
                event
            })
            .collect();
        check_events(&name, "aerial-landing", events);
    }
}
