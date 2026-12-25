use rmgr_analysis::{describe_match, Game};

use crate::support::{check_calls, json};

#[test]
fn match_details_calls() {
    check_calls("matchDetails", &[], |call| {
        Some(json(describe_match(&Game::new(call.replay(0)))))
    });
}
