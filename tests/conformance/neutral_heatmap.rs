use rmgr_analysis::detectors::collect_heatmap_points;
use rmgr_analysis::Game;

use crate::support::{check_calls, json};

#[test]
fn neutral_heatmap() {
    check_calls("neutralHeatmap", &[], |call| {
        Some(match call.name.as_str() {
            "collectHeatmapPoints" => json(collect_heatmap_points(
                &Game::new(call.replay(0)),
                call.int(1) as u8,
                call.int(2) as u8,
                call.args[3].as_bool() == Some(true),
            )),
            _ => return None,
        })
    });
}
