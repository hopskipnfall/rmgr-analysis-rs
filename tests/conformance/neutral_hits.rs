use rmgr_analysis::detectors::{
    classify_neutral_opening, compute_neutral_hit_events, compute_neutral_hits_per_stock,
};
use rmgr_analysis::Game;
use serde_json::{json, Value};

use crate::support::{check_calls, difference, fixture, fixture_names, json, read_gz, EXACT};

#[test]
fn neutral_hits() {
    // Not public: see the unit tests of the module.
    let skipped = [
        "isActionableState",
        "isAttackActionState",
        "isJumpActionState",
    ];
    check_calls("neutralHits", &skipped, |call| {
        let game = Game::new(call.replay(0));
        Some(match call.name.as_str() {
            "classifyNeutralOpening" => json(classify_neutral_opening(
                &game,
                call.int(1) as usize,
                call.int(2) as u8,
                call.int(3) as u8,
            )),
            "computeNeutralHitEvents" => json(compute_neutral_hit_events(&game)),
            "computeNeutralHitsPerStock" => json(compute_neutral_hits_per_stock(&game)),
            _ => return None,
        })
    });
}

/// A neutral hit as the match analysis lists it.
fn as_play(mut event: Value) -> Value {
    if let Some(event) = event.as_object_mut() {
        event.remove("frame");
        event.remove("endFrame");
        if let Some(index) = event.remove("frameIndex") {
            event.insert("startFrameIndex".into(), index);
        }
    }
    event
}

/// Every neutral hit in the whole analysis of every sample replay.
#[test]
fn neutral_hits_of_the_analyses() {
    let mut count = 0;
    for name in fixture_names() {
        let analysis: Value =
            serde_json::from_str(&read_gz(&format!("analyses/{name}.json.gz"))).unwrap();
        let expected: Vec<&Value> = analysis["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["kind"] == "neutral-hit")
            .collect();
        let replay = fixture(&name);
        let game = Game::new(&replay);
        let actual: Vec<Value> = compute_neutral_hit_events(&game)
            .iter()
            .map(|event| as_play(json(event)))
            .collect();
        count += expected.len();
        if let Some(diff) = difference(&json!(expected), &json!(actual), EXACT, "") {
            panic!("{name}: {diff}");
        }
    }
    println!("neutral hits in the analyses: {count}");
    assert!(count > 0);
}
