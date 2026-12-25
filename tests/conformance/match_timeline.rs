use rmgr_analysis::detectors::{compute_advantage_timeline, find_stock_loss_frames};
use rmgr_analysis::Game;
use serde_json::Value;

use crate::support::{check_calls, difference, fixture, fixture_names, json, read_gz, EXACT};

#[test]
fn match_timeline() {
    check_calls("matchTimeline", &[], |call| {
        Some(match call.name.as_str() {
            "computeAdvantageTimeline" => {
                json(compute_advantage_timeline(&Game::new(call.replay(0))))
            }
            "findStockLossFrames" => json(find_stock_loss_frames(
                call.replay(0),
                call.int(1) as u8,
                call.int(2) as u8,
            )),
            _ => return None,
        })
    });
}

/// The timeline in the whole analysis of every sample replay that has one.
#[test]
fn timelines_of_the_analyses() {
    let mut count = 0;
    for name in fixture_names() {
        let analysis: Value =
            serde_json::from_str(&read_gz(&format!("analyses/{name}.json.gz"))).unwrap();
        let Some(expected) = analysis.get("timeline") else {
            continue;
        };
        let replay = fixture(&name);
        let actual = json(compute_advantage_timeline(&Game::new(&replay)));
        count += 1;
        if let Some(diff) = difference(expected, &actual, EXACT, "") {
            panic!("{name}: {diff}");
        }
    }
    println!("timelines in the analyses: {count}");
    assert!(count > 0);
}
