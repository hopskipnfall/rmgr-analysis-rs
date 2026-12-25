use rmgr_analysis::detectors::{compute_advantage_timeline, find_stock_loss_frames};
use rmgr_analysis::Game;

use crate::support::{check_calls, json};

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
